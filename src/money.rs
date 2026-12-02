//! Amounts in minor units (kuruş, cent), never floats.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// An amount in minor units: `Money::from_minor(3456)` is 34.56 TL (or EUR, USD ...).
///
/// PayTR expects two different spellings of the same amount, and this type produces both:
///
/// - `payment_amount` (get-token) and `total_amount` (callback) are integers in minor units:
///   [`to_minor_string`](Self::to_minor_string) gives `"3456"`.
/// - basket unit prices and the refund `return_amount` are decimals with a `.` separator:
///   [`to_decimal_string`](Self::to_decimal_string) gives `"34.56"`.
///
/// There is no conversion from `f32`/`f64` on purpose: parse a decimal string with [`Money::parse`] instead, so
/// `34.56` is never stored as `34.559999`.
///
/// ```
/// use laravel_paytr::Money;
///
/// let amount = Money::parse("34.56")?;
/// assert_eq!(amount.minor(), 3456);
/// assert_eq!(amount.to_minor_string(), "3456");
/// assert_eq!(amount.to_decimal_string(), "34.56");
/// assert_eq!(Money::from_major(10).to_decimal_string(), "10.00");
/// # Ok::<(), laravel_paytr::Error>(())
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Money(u64);

impl Money {
    /// Zero.
    pub const ZERO: Self = Self(0);

    /// An amount in minor units (kuruş): `3456` is 34.56.
    #[must_use]
    pub const fn from_minor(minor: u64) -> Self {
        Self(minor)
    }

    /// A whole amount in major units: `from_major(10)` is 10.00. Saturates at `u64::MAX` minor units.
    #[must_use]
    pub const fn from_major(major: u64) -> Self {
        Self(major.saturating_mul(100))
    }

    /// Parse a decimal amount with a `.` separator and at most two decimals: `"34.56"`, `"34.5"`, `"34"`.
    ///
    /// # Errors
    ///
    /// [`Error::Validation`] for anything else: signs, spaces, a `,` separator, three decimals, an empty string or
    /// an overflowing amount.
    pub fn parse(value: &str) -> Result<Self> {
        parse_decimal(value, '.').ok_or_else(|| Error::validation("amount", "must be a decimal like 34.56"))
    }

    /// Parse an integer amount in minor units, as PayTR sends `total_amount`: `"3456"`.
    ///
    /// # Errors
    ///
    /// [`Error::Validation`] unless the value is only ASCII digits and fits in a `u64`.
    pub fn parse_minor(value: &str) -> Result<Self> {
        parse_digits(value)
            .map(Self)
            .ok_or_else(|| Error::validation("amount", "must be an integer amount in minor units"))
    }

    /// The amount in minor units.
    #[must_use]
    pub const fn minor(self) -> u64 {
        self.0
    }

    /// Whether the amount is zero.
    #[must_use]
    pub const fn is_zero(self) -> bool {
        self.0 == 0
    }

    /// `"3456"` for 34.56: the spelling of `payment_amount` and `total_amount`.
    #[must_use]
    pub fn to_minor_string(self) -> String {
        self.0.to_string()
    }

    /// `"34.56"` for 34.56, always with two decimals: the spelling of basket prices and refund amounts.
    #[must_use]
    pub fn to_decimal_string(self) -> String {
        format!("{}.{:02}", self.0 / 100, self.0 % 100)
    }

    /// `self + other`, or `None` on overflow.
    #[must_use]
    pub const fn checked_add(self, other: Self) -> Option<Self> {
        match self.0.checked_add(other.0) {
            Some(sum) => Some(Self(sum)),
            None => None,
        }
    }

    /// `self * quantity`, or `None` on overflow.
    #[must_use]
    pub const fn checked_mul(self, quantity: u64) -> Option<Self> {
        match self.0.checked_mul(quantity) {
            Some(product) => Some(Self(product)),
            None => None,
        }
    }
}

impl fmt::Display for Money {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_decimal_string())
    }
}

impl FromStr for Money {
    type Err = Error;

    fn from_str(value: &str) -> Result<Self> {
        Self::parse(value)
    }
}

fn parse_digits(value: &str) -> Option<u64> {
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }

    value.parse().ok()
}

/// A decimal with `separator` and at most two decimals, in minor units.
pub(crate) fn parse_decimal(value: &str, separator: char) -> Option<Money> {
    let (whole, fraction) = match value.split_once(separator) {
        Some((whole, fraction)) => (whole, fraction),
        None => (value, ""),
    };

    if value.ends_with(separator) || fraction.len() > 2 {
        return None;
    }

    let whole = parse_digits(whole)?;
    let fraction = match fraction.len() {
        0 => 0,
        1 => parse_digits(fraction)? * 10,
        _ => parse_digits(fraction)?,
    };

    whole.checked_mul(100)?.checked_add(fraction).map(Money)
}

/// A decimal amount as PayTR's status service spells it: `"10.80"`, `"10,8"` or `"10"`.
pub(crate) fn parse_lenient(value: &str) -> Option<Money> {
    let value = value.trim();

    if value.contains('.') && value.contains(',') {
        return None;
    }

    parse_decimal(value, '.').or_else(|| parse_decimal(value, ','))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_decimals_without_floats() {
        assert_eq!(Money::parse("34.56").unwrap().minor(), 3456);
        assert_eq!(Money::parse("34.5").unwrap().minor(), 3450);
        assert_eq!(Money::parse("34").unwrap().minor(), 3400);
        assert_eq!(Money::parse("0.01").unwrap().minor(), 1);
        assert_eq!(Money::parse("0.29").unwrap().minor(), 29);
        assert_eq!(Money::parse("1.10").unwrap().minor(), 110);
    }

    #[test]
    fn rejects_malformed_decimals() {
        for bad in [
            "", ".", "1.", ".5", "1.234", "-1", "+1", "1,5", " 1", "1 ", "1e3", "١", "1.2.3",
        ] {
            assert!(Money::parse(bad).is_err(), "{bad:?}");
        }
        assert!(Money::parse("184467440737095516.16").is_err());
    }

    #[test]
    fn minor_units_are_digits_only() {
        assert_eq!(Money::parse_minor("3456").unwrap().minor(), 3456);
        assert!(Money::parse_minor("34.56").is_err());
        assert!(Money::parse_minor("").is_err());
        assert!(Money::parse_minor("-1").is_err());
    }

    #[test]
    fn formats_both_spellings() {
        let amount = Money::from_minor(3456);
        assert_eq!(amount.to_minor_string(), "3456");
        assert_eq!(amount.to_decimal_string(), "34.56");
        assert_eq!(Money::from_minor(5).to_decimal_string(), "0.05");
        assert_eq!(Money::from_major(7).to_string(), "7.00");
    }

    #[test]
    fn lenient_parsing_for_status_answers() {
        assert_eq!(parse_lenient("10,8"), Some(Money::from_minor(1080)));
        assert_eq!(parse_lenient("10.80"), Some(Money::from_minor(1080)));
        assert_eq!(parse_lenient("10"), Some(Money::from_minor(1000)));
        assert_eq!(parse_lenient("1.000,50"), None);
    }
}
