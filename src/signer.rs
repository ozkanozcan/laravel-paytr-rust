//! The `paytr_token` and callback `hash` computations.

use std::fmt;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

use crate::types::Secret;

type HmacSha256 = Hmac<Sha256>;

/// The values of a get-token request that go into its `paytr_token`, in PayTR's order. Every value is the exact
/// string that is sent.
#[derive(Debug, Clone, Copy)]
pub struct TokenFields<'a> {
    /// The client's public IP address.
    pub user_ip: &'a str,
    /// The order id.
    pub merchant_oid: &'a str,
    /// The customer's email.
    pub email: &'a str,
    /// The amount in minor units, such as `3456`.
    pub payment_amount: &'a str,
    /// The base64 basket, exactly as sent.
    pub user_basket: &'a str,
    /// `0` or `1`.
    pub no_installment: &'a str,
    /// `0` or `2` to `12`.
    pub max_installment: &'a str,
    /// `TL`, `EUR`, `USD`, `GBP` or `RUB`.
    pub currency: &'a str,
    /// `0` or `1`.
    pub test_mode: &'a str,
}

/// Computes PayTR's tokens: `base64(HMAC-SHA256(key = merchant_key, message = fields + merchant_salt))`.
///
/// The formulas come from the PayTR developer documentation (<https://dev.paytr.com>):
///
/// | Use | Message |
/// | --- | --- |
/// | get-token `paytr_token` | `merchant_id + user_ip + merchant_oid + email + payment_amount + user_basket + no_installment + max_installment + currency + test_mode + merchant_salt` |
/// | callback `hash` | `merchant_oid + merchant_salt + status + total_amount` |
/// | refund `paytr_token` | `merchant_id + merchant_oid + return_amount + merchant_salt` (`reference_no` is not part of it) |
/// | status `paytr_token` | `merchant_id + merchant_oid + merchant_salt` |
///
/// `Debug` redacts the key and the salt.
#[derive(Clone)]
pub struct Signer {
    merchant_id: String,
    key: Secret,
    salt: Secret,
}

impl fmt::Debug for Signer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Signer")
            .field("merchant_id", &self.merchant_id)
            .field("key", &self.key)
            .field("salt", &self.salt)
            .finish()
    }
}

impl Signer {
    /// A signer for one store.
    #[must_use]
    pub fn new(
        merchant_id: impl Into<String>,
        merchant_key: impl Into<Secret>,
        merchant_salt: impl Into<Secret>,
    ) -> Self {
        Self {
            merchant_id: merchant_id.into(),
            key: merchant_key.into(),
            salt: merchant_salt.into(),
        }
    }

    /// The merchant id (store number).
    #[must_use]
    pub fn merchant_id(&self) -> &str {
        &self.merchant_id
    }

    /// The get-token `paytr_token`.
    #[must_use]
    pub fn get_token(&self, fields: &TokenFields<'_>) -> String {
        self.sign(&[
            &self.merchant_id,
            fields.user_ip,
            fields.merchant_oid,
            fields.email,
            fields.payment_amount,
            fields.user_basket,
            fields.no_installment,
            fields.max_installment,
            fields.currency,
            fields.test_mode,
            self.salt.expose(),
        ])
    }

    /// The `hash` PayTR sends with a callback, for these raw field values.
    #[must_use]
    pub fn callback_hash(&self, merchant_oid: &str, status: &str, total_amount: &str) -> String {
        STANDARD.encode(
            self.callback_mac(merchant_oid, status, total_amount)
                .finalize()
                .into_bytes(),
        )
    }

    /// Check a callback `hash` in constant time. The hash is base64-decoded and compared as bytes, so a malformed
    /// hash is simply a mismatch.
    #[must_use]
    pub fn verify_callback_hash(&self, merchant_oid: &str, status: &str, total_amount: &str, hash: &str) -> bool {
        let Ok(received) = STANDARD.decode(hash.trim().as_bytes()) else {
            return false;
        };

        self.callback_mac(merchant_oid, status, total_amount)
            .verify_slice(&received)
            .is_ok()
    }

    /// The refund `paytr_token`. `return_amount` is the decimal string that is sent, such as `11.97`.
    #[must_use]
    pub fn refund(&self, merchant_oid: &str, return_amount: &str) -> String {
        self.sign(&[&self.merchant_id, merchant_oid, return_amount, self.salt.expose()])
    }

    /// The status query `paytr_token`.
    #[must_use]
    pub fn status(&self, merchant_oid: &str) -> String {
        self.sign(&[&self.merchant_id, merchant_oid, self.salt.expose()])
    }

    fn callback_mac(&self, merchant_oid: &str, status: &str, total_amount: &str) -> HmacSha256 {
        self.mac(&[merchant_oid, self.salt.expose(), status, total_amount])
    }

    fn sign(&self, parts: &[&str]) -> String {
        STANDARD.encode(self.mac(parts).finalize().into_bytes())
    }

    fn mac(&self, parts: &[&str]) -> HmacSha256 {
        // HMAC accepts keys of any length, so this never fails; an empty key is refused earlier by the client.
        let mut mac = <HmacSha256 as KeyInit>::new_from_slice(self.key.expose().as_bytes())
            .unwrap_or_else(|_| <HmacSha256 as KeyInit>::new(&Default::default()));

        for part in parts {
            mac.update(part.as_bytes());
        }

        mac
    }
}
