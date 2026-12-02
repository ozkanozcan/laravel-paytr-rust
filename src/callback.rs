//! The payment result PayTR posts to the callback URL ("Bildirim URL").

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::{Error, FailedReason, Result};
use crate::money::Money;
use crate::signer::Signer;
use crate::types::{Currency, MerchantOid, PaymentStatus, PaymentType};

/// The answer PayTR expects from the callback URL, as plain text, for every notification (repeats included).
pub const CALLBACK_RESPONSE: &str = "OK";

/// The fields of a callback POST, before verification. Turn it into a [`Callback`] with
/// [`verify`](Self::verify); nothing in here can be trusted until then.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CallbackForm {
    fields: BTreeMap<String, String>,
}

/// The fields PayTR documents; a repeated one makes the form ambiguous, so it is refused.
const KNOWN_FIELDS: [&str; 10] = [
    "merchant_oid",
    "status",
    "total_amount",
    "hash",
    "failed_reason_code",
    "failed_reason_msg",
    "test_mode",
    "payment_type",
    "currency",
    "payment_amount",
];

impl CallbackForm {
    /// Parse an `application/x-www-form-urlencoded` body.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidCallback`] when a documented field appears twice.
    pub fn from_urlencoded(body: &[u8]) -> Result<Self> {
        Self::from_pairs(form_urlencoded::parse(body).map(|(key, value)| (key.into_owned(), value.into_owned())))
    }

    /// Build it from field pairs, such as an already decoded form.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidCallback`] when a documented field appears twice.
    pub fn from_pairs<K: Into<String>, V: Into<String>>(pairs: impl IntoIterator<Item = (K, V)>) -> Result<Self> {
        let mut fields = BTreeMap::new();

        for (key, value) in pairs {
            let key = key.into();

            if KNOWN_FIELDS.contains(&key.as_str()) && fields.contains_key(&key) {
                return Err(Error::InvalidCallback(format!("the field {key} is repeated")));
            }

            fields.entry(key).or_insert_with(|| value.into());
        }

        Ok(Self { fields })
    }

    /// A raw field.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&str> {
        self.fields.get(name).map(String::as_str)
    }

    fn required(&self, name: &str) -> Result<&str> {
        self.get(name)
            .ok_or_else(|| Error::InvalidCallback(format!("the field {name} is missing")))
    }

    /// Check the `hash` in constant time against `merchant_oid + merchant_salt + status + total_amount`, then parse
    /// the fields.
    ///
    /// The hash is checked over the raw strings before anything is parsed, exactly as PayTR computed it.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidCallback`] when `merchant_oid`, `status`, `total_amount` or `hash` is missing,
    /// [`Error::InvalidHash`] when the hash does not match, and [`Error::InvalidCallback`] when a signed field is
    /// malformed even though the hash matches.
    pub fn verify(&self, signer: &Signer) -> Result<Callback> {
        let merchant_oid = self.required("merchant_oid")?;
        let status = self.required("status")?;
        let total_amount = self.required("total_amount")?;
        let hash = self.required("hash")?;

        if !signer.verify_callback_hash(merchant_oid, status, total_amount, hash) {
            return Err(Error::InvalidHash);
        }

        let malformed = |field: &str| Error::InvalidCallback(format!("the field {field} is malformed"));

        let status = match status {
            "success" => PaymentStatus::Success,
            "failed" => PaymentStatus::Failed,
            _ => return Err(malformed("status")),
        };
        let merchant_oid = MerchantOid::new(merchant_oid).map_err(|_| malformed("merchant_oid"))?;
        let total_amount = Money::parse_minor(total_amount).map_err(|_| malformed("total_amount"))?;

        // The unsigned fields are informative only; a malformed one is dropped rather than failing the callback.
        let non_empty = |name: &str| self.get(name).map(str::trim).filter(|value| !value.is_empty());

        Ok(Callback {
            merchant_oid,
            status,
            total_amount,
            payment_amount: non_empty("payment_amount").and_then(|value| Money::parse_minor(value).ok()),
            currency: non_empty("currency").and_then(|value| value.parse().ok()),
            payment_type: non_empty("payment_type").map(PaymentType::from_code),
            test_mode: non_empty("test_mode") == Some("1"),
            failed_reason_code: non_empty("failed_reason_code").map(FailedReason::from_code),
            failed_reason_msg: non_empty("failed_reason_msg").map(str::to_owned),
        })
    }
}

/// A callback whose hash was verified.
///
/// Only `merchant_oid`, `status` and `total_amount` are covered by PayTR's hash. The other fields are sent alongside
/// and are informative: before fulfilling an order, compare `total_amount` with the order total you stored when you
/// created the payment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Callback {
    /// The order id from get-token.
    pub merchant_oid: MerchantOid,
    /// `success` or `failed`.
    pub status: PaymentStatus,
    /// The amount collected, in minor units. It can be higher than `payment_amount` (instalment interest), which is
    /// not an error.
    pub total_amount: Money,
    /// The `payment_amount` sent to get-token (sent by PayTR with successful payments). Not covered by the hash.
    pub payment_amount: Option<Money>,
    /// The payment currency (successful payments). Not covered by the hash.
    pub currency: Option<Currency>,
    /// `card` or `eft`. Not covered by the hash.
    pub payment_type: Option<PaymentType>,
    /// Whether this was a test payment (`test_mode=1`). Not covered by the hash.
    pub test_mode: bool,
    /// Why a failed payment was not approved. Not covered by the hash.
    pub failed_reason_code: Option<FailedReason>,
    /// PayTR's explanation of a failure, in Turkish. Not covered by the hash.
    pub failed_reason_msg: Option<String>,
}

impl Callback {
    /// Whether the payment was approved.
    #[must_use]
    pub fn is_success(&self) -> bool {
        self.status == PaymentStatus::Success
    }
}

impl Serialize for FailedReason {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for FailedReason {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let code = String::deserialize(deserializer)?;
        Ok(Self::from_code(&code))
    }
}
