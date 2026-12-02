//! Validated value types for the PayTR fields with rules.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// A secret string (merchant key, merchant salt). `Debug` prints `<redacted>`, and there is no `Display`.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    /// Wrap a secret.
    #[must_use]
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// The secret itself. Never log it.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.0
    }

    /// Whether it is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(if self.0.is_empty() { "<unset>" } else { "<redacted>" })
    }
}

impl From<String> for Secret {
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<&str> for Secret {
    fn from(value: &str) -> Self {
        Self(value.to_owned())
    }
}

/// The most characters a `merchant_oid` may have.
pub const MAX_MERCHANT_OID_LEN: usize = 64;

/// A merchant order id: 1 to 64 ASCII letters and digits, unique per payment attempt.
///
/// PayTR rejects any other character (no `-`, `_` or spaces), so `ORDER-42` must become `ORDER42`.
///
/// ```
/// use laravel_paytr::MerchantOid;
///
/// assert!(MerchantOid::new("ORDER42").is_ok());
/// assert!(MerchantOid::new("ORDER-42").is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct MerchantOid(String);

impl MerchantOid {
    /// Validate an order id.
    ///
    /// # Errors
    ///
    /// [`Error::Validation`] unless it is 1 to 64 ASCII alphanumeric characters.
    pub fn new(value: impl Into<String>) -> Result<Self> {
        let value = value.into();

        if !is_alphanumeric(&value, MAX_MERCHANT_OID_LEN) {
            return Err(Error::validation(
                "merchant_oid",
                "must be 1 to 64 ASCII letters and digits (no dashes, underscores or spaces)",
            ));
        }

        Ok(Self(value))
    }

    /// The order id.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for MerchantOid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for MerchantOid {
    type Error = Error;

    fn try_from(value: String) -> Result<Self> {
        Self::new(value)
    }
}

impl From<MerchantOid> for String {
    fn from(value: MerchantOid) -> Self {
        value.0
    }
}

impl FromStr for MerchantOid {
    type Err = Error;

    fn from_str(value: &str) -> Result<Self> {
        Self::new(value)
    }
}

/// An optional refund reference: 1 to 64 ASCII letters and digits. It is sent with the refund (not part of the
/// token) and comes back from the status service.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ReferenceNo(String);

impl ReferenceNo {
    /// Validate a reference.
    ///
    /// # Errors
    ///
    /// [`Error::Validation`] unless it is 1 to 64 ASCII alphanumeric characters.
    pub fn new(value: impl Into<String>) -> Result<Self> {
        let value = value.into();

        if !is_alphanumeric(&value, 64) {
            return Err(Error::validation(
                "reference_no",
                "must be 1 to 64 ASCII letters and digits",
            ));
        }

        Ok(Self(value))
    }

    /// The reference.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn is_alphanumeric(value: &str, max: usize) -> bool {
    !value.is_empty() && value.len() <= max && value.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

/// The payment currency. PayTR assumes `TL` when none is sent; this crate always sends one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Currency {
    /// Turkish lira, sent as `TL` (PayTR also accepts `TRY`, which parses to this).
    #[default]
    #[serde(rename = "TL", alias = "TRY")]
    Tl,
    /// Euro.
    #[serde(rename = "EUR")]
    Eur,
    /// US dollar.
    #[serde(rename = "USD")]
    Usd,
    /// Pound sterling.
    #[serde(rename = "GBP")]
    Gbp,
    /// Russian rouble.
    #[serde(rename = "RUB")]
    Rub,
}

impl Currency {
    /// The code as it is sent and hashed.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Tl => "TL",
            Self::Eur => "EUR",
            Self::Usd => "USD",
            Self::Gbp => "GBP",
            Self::Rub => "RUB",
        }
    }
}

impl fmt::Display for Currency {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Currency {
    type Err = Error;

    fn from_str(value: &str) -> Result<Self> {
        match value.trim().to_ascii_uppercase().as_str() {
            "TL" | "TRY" => Ok(Self::Tl),
            "EUR" => Ok(Self::Eur),
            "USD" => Ok(Self::Usd),
            "GBP" => Ok(Self::Gbp),
            "RUB" => Ok(Self::Rub),
            _ => Err(Error::validation("currency", "must be TL, TRY, EUR, USD, GBP or RUB")),
        }
    }
}

/// The language of PayTR's payment pages.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Lang {
    /// Turkish (PayTR's default).
    #[default]
    Tr,
    /// English.
    En,
}

impl Lang {
    /// The code as it is sent.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Tr => "tr",
            Self::En => "en",
        }
    }
}

impl FromStr for Lang {
    type Err = Error;

    fn from_str(value: &str) -> Result<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "" | "tr" => Ok(Self::Tr),
            "en" => Ok(Self::En),
            _ => Err(Error::validation("lang", "must be tr or en")),
        }
    }
}

/// The payment result in a callback.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PaymentStatus {
    /// `success`: the payment was approved.
    Success,
    /// `failed`: the payment was not approved.
    Failed,
}

impl PaymentStatus {
    /// `success` or `failed`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Failed => "failed",
        }
    }
}

impl fmt::Display for PaymentStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// How the customer paid, from a callback's `payment_type`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PaymentType {
    /// `card`.
    Card,
    /// `eft` (bank transfer).
    Eft,
    /// Anything else, as PayTR sent it.
    Other(String),
}

impl PaymentType {
    pub(crate) fn from_code(value: &str) -> Self {
        match value {
            "card" => Self::Card,
            "eft" => Self::Eft,
            other => Self::Other(other.to_owned()),
        }
    }

    /// The type as PayTR spells it.
    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Card => "card",
            Self::Eft => "eft",
            Self::Other(other) => other,
        }
    }
}

/// Check an email the way PayTR's get-token documents it: at most 100 characters, ASCII only (no Turkish
/// characters), one `@` with something on both sides, no spaces or control characters.
pub(crate) fn validate_email(email: &str) -> Result<()> {
    let invalid = |message: &str| Err(Error::validation("email", message));

    if email.is_empty() || email.len() > 100 {
        return invalid("must be 1 to 100 characters");
    }
    if !email.is_ascii() {
        return invalid("must be ASCII (no Turkish or other non-ASCII characters)");
    }
    if email
        .bytes()
        .any(|byte| byte.is_ascii_whitespace() || byte.is_ascii_control() || b"<>\"(),;:\\[]".contains(&byte))
    {
        return invalid("contains a character that is not allowed");
    }

    match email.split_once('@') {
        Some((local, domain)) if !local.is_empty() && !domain.is_empty() && !domain.contains('@') => Ok(()),
        _ => invalid("must look like name@example.com"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merchant_oid_rules() {
        assert!(MerchantOid::new("A").is_ok());
        assert!(MerchantOid::new("a".repeat(64)).is_ok());
        assert!(MerchantOid::new("a".repeat(65)).is_err());
        assert!(MerchantOid::new("").is_err());
        for bad in ["ORDER-1", "ORDER_1", "ORDER 1", "SİPARİŞ1", "1;DROP"] {
            assert!(MerchantOid::new(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn email_rules() {
        assert!(validate_email("buyer@example.com").is_ok());
        assert!(validate_email(&format!("{}@example.com", "a".repeat(88))).is_ok());
        assert!(validate_email(&format!("{}@example.com", "a".repeat(89))).is_err());
        for bad in [
            "",
            "buyer",
            "@example.com",
            "buyer@",
            "a@b@c",
            "çağrı@example.com",
            "a b@example.com",
        ] {
            assert!(validate_email(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn currency_parsing() {
        assert_eq!("TRY".parse::<Currency>().unwrap(), Currency::Tl);
        assert_eq!("tl".parse::<Currency>().unwrap(), Currency::Tl);
        assert_eq!("EUR".parse::<Currency>().unwrap().as_str(), "EUR");
        assert!("JPY".parse::<Currency>().is_err());
    }

    #[test]
    fn secrets_are_redacted() {
        assert_eq!(format!("{:?}", Secret::new("hunter2")), "<redacted>");
        assert_eq!(format!("{:?}", Secret::default()), "<unset>");
    }
}
