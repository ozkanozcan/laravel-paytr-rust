//! The `user_basket` field.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use crate::error::{Error, Result};
use crate::money::Money;

/// One basket line: product name, unit price and quantity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BasketItem {
    /// The product name shown to the customer.
    pub name: String,
    /// The price of one unit.
    pub unit_price: Money,
    /// How many units.
    pub quantity: u32,
}

impl BasketItem {
    /// A basket line.
    #[must_use]
    pub fn new(name: impl Into<String>, unit_price: Money, quantity: u32) -> Self {
        Self {
            name: name.into(),
            unit_price,
            quantity,
        }
    }
}

/// The order contents PayTR shows on the payment page.
///
/// PayTR wants `base64(JSON array of [name, unit price as a decimal string, quantity])`, and the token is computed
/// over that base64 string. [`encode`](Self::encode) writes the JSON the way PHP's `json_encode` and Python's
/// `json.dumps` do by default (non-ASCII characters as `\uXXXX`), so a basket hashes the same as in PayTR's own
/// samples.
///
/// ```
/// use laravel_paytr::{Basket, Money};
///
/// let basket = Basket::new()
///     .item("Sample product", Money::parse("18.00")?, 1)
///     .item("Pen", Money::parse("33.25")?, 2);
///
/// assert_eq!(basket.to_json(), r#"[["Sample product","18.00",1],["Pen","33.25",2]]"#);
/// assert_eq!(basket.total(), Some(Money::parse("84.50")?));
/// # Ok::<(), laravel_paytr::Error>(())
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Basket {
    items: Vec<BasketItem>,
}

impl Basket {
    /// An empty basket.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a line.
    #[must_use]
    pub fn item(mut self, name: impl Into<String>, unit_price: Money, quantity: u32) -> Self {
        self.items.push(BasketItem::new(name, unit_price, quantity));
        self
    }

    /// Add a line.
    pub fn push(&mut self, item: BasketItem) -> &mut Self {
        self.items.push(item);
        self
    }

    /// The lines.
    #[must_use]
    pub fn items(&self) -> &[BasketItem] {
        &self.items
    }

    /// The sum of unit price times quantity, or `None` on overflow. PayTR does not require it to equal
    /// `payment_amount` (shipping, discounts), so the client does not check it.
    #[must_use]
    pub fn total(&self) -> Option<Money> {
        self.items.iter().try_fold(Money::ZERO, |sum, item| {
            sum.checked_add(item.unit_price.checked_mul(u64::from(item.quantity))?)
        })
    }

    /// Check the basket: at least one line, every name non-empty, every quantity at least 1.
    ///
    /// # Errors
    ///
    /// [`Error::Validation`] for `user_basket`.
    pub fn validate(&self) -> Result<()> {
        if self.items.is_empty() {
            return Err(Error::validation("user_basket", "must contain at least one item"));
        }

        for item in &self.items {
            if item.name.trim().is_empty() {
                return Err(Error::validation("user_basket", "every item needs a name"));
            }
            if item.quantity == 0 {
                return Err(Error::validation(
                    "user_basket",
                    "every item needs a quantity of at least 1",
                ));
            }
        }

        Ok(())
    }

    /// The JSON array, before base64.
    #[must_use]
    pub fn to_json(&self) -> String {
        let mut json = String::from("[");

        for (index, item) in self.items.iter().enumerate() {
            if index > 0 {
                json.push(',');
            }
            json.push('[');
            push_json_string(&mut json, &item.name);
            json.push(',');
            push_json_string(&mut json, &item.unit_price.to_decimal_string());
            json.push(',');
            json.push_str(&item.quantity.to_string());
            json.push(']');
        }

        json.push(']');
        json
    }

    /// The `user_basket` value: base64 of [`to_json`](Self::to_json).
    #[must_use]
    pub fn encode(&self) -> String {
        STANDARD.encode(self.to_json())
    }
}

/// A JSON string literal with every non-ASCII character escaped as `\uXXXX` (UTF-16, lowercase hex).
fn push_json_string(out: &mut String, value: &str) {
    out.push('"');

    for character in value.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            ' '..='~' => out.push(character),
            _ => {
                let mut units = [0_u16; 2];
                for unit in character.encode_utf16(&mut units) {
                    out.push_str(&format!("\\u{unit:04x}"));
                }
            }
        }
    }

    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_like_php() {
        let basket = Basket::new().item("Ürün \"A\" \\ 😀", Money::from_minor(5), 3);

        assert_eq!(
            basket.to_json(),
            r#"[["\u00dcr\u00fcn \"A\" \\ \ud83d\ude00","0.05",3]]"#
        );
        assert!(serde_json::from_str::<serde_json::Value>(&basket.to_json()).is_ok());
    }

    #[test]
    fn validation() {
        assert!(Basket::new().validate().is_err());
        assert!(Basket::new().item(" ", Money::from_minor(1), 1).validate().is_err());
        assert!(Basket::new().item("A", Money::from_minor(1), 0).validate().is_err());
        assert!(Basket::new().item("A", Money::ZERO, 1).validate().is_ok());
    }
}
