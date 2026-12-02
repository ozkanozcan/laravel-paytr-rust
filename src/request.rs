//! The get-token and refund requests.

use std::net::IpAddr;

use crate::basket::Basket;
use crate::error::{Error, Result};
use crate::money::Money;
use crate::types::{Currency, Lang, MerchantOid, ReferenceNo, validate_email};

/// One payment: everything get-token needs besides the store credentials.
///
/// ```
/// use laravel_paytr::{Basket, Currency, MerchantOid, Money, PaymentRequest};
///
/// let request = PaymentRequest::new(
///     MerchantOid::new("ORDER42")?,
///     "buyer@example.com",
///     "203.0.113.10".parse().unwrap(),
///     Money::parse("84.50")?,
///     Basket::new().item("Sample product", Money::parse("84.50")?, 1),
/// )
/// .customer("Ada Yılmaz", "Atatürk Cd. 1, İstanbul", "05555555555")
/// .currency(Currency::Tl)
/// .max_installment(6)?;
/// # let _ = request;
/// # Ok::<(), laravel_paytr::Error>(())
/// ```
#[derive(Debug, Clone)]
pub struct PaymentRequest {
    pub(crate) merchant_oid: MerchantOid,
    pub(crate) email: String,
    pub(crate) user_ip: IpAddr,
    pub(crate) payment_amount: Money,
    pub(crate) basket: Basket,
    pub(crate) currency: Currency,
    pub(crate) no_installment: bool,
    pub(crate) max_installment: u8,
    pub(crate) user_name: String,
    pub(crate) user_address: String,
    pub(crate) user_phone: String,
    pub(crate) ok_url: Option<String>,
    pub(crate) fail_url: Option<String>,
    pub(crate) timeout_limit: Option<u32>,
    pub(crate) lang: Option<Lang>,
}

impl PaymentRequest {
    /// A payment of `payment_amount` for `basket`.
    ///
    /// `user_ip` must be the customer's public IP address. Behind a load balancer, configure the framework's trusted
    /// proxies so `request.ip()` is the client and not the proxy. When testing on your own machine, the request comes
    /// from `127.0.0.1`: send your public IP instead (PayTR documents this), for example from `curl ifconfig.me`.
    #[must_use]
    pub fn new(
        merchant_oid: MerchantOid,
        email: impl Into<String>,
        user_ip: IpAddr,
        payment_amount: Money,
        basket: Basket,
    ) -> Self {
        Self {
            merchant_oid,
            email: email.into(),
            user_ip,
            payment_amount,
            basket,
            currency: Currency::Tl,
            no_installment: false,
            max_installment: 0,
            user_name: String::new(),
            user_address: String::new(),
            user_phone: String::new(),
            ok_url: None,
            fail_url: None,
            timeout_limit: None,
            lang: None,
        }
    }

    /// The customer's name (max 60 characters), address (max 400) and phone (max 20). PayTR requires all three.
    #[must_use]
    pub fn customer(mut self, name: impl Into<String>, address: impl Into<String>, phone: impl Into<String>) -> Self {
        self.user_name = name.into();
        self.user_address = address.into();
        self.user_phone = phone.into();
        self
    }

    /// The currency (default `TL`).
    #[must_use]
    pub const fn currency(mut self, currency: Currency) -> Self {
        self.currency = currency;
        self
    }

    /// Hide the instalment options (`no_installment=1`).
    #[must_use]
    pub const fn no_installment(mut self, no_installment: bool) -> Self {
        self.no_installment = no_installment;
        self
    }

    /// The most instalments to offer: `0` (PayTR's maximum, the default) or `2` to `12`.
    ///
    /// # Errors
    ///
    /// [`Error::Validation`] for `1` or anything above `12`.
    pub fn max_installment(mut self, max: u8) -> Result<Self> {
        if max == 1 || max > 12 {
            return Err(Error::validation("max_installment", "must be 0 or 2 to 12"));
        }

        self.max_installment = max;
        Ok(self)
    }

    /// Where the customer lands after paying, instead of the configured `PAYTR_OK_URL`. Landing there does not mean
    /// the payment is approved: only the callback confirms it.
    #[must_use]
    pub fn ok_url(mut self, url: impl Into<String>) -> Self {
        self.ok_url = Some(url.into());
        self
    }

    /// Where the customer lands when something goes wrong, instead of the configured `PAYTR_FAIL_URL`.
    #[must_use]
    pub fn fail_url(mut self, url: impl Into<String>) -> Self {
        self.fail_url = Some(url.into());
        self
    }

    /// Minutes the customer has to pay, instead of the configured `PAYTR_TIMEOUT_LIMIT`.
    #[must_use]
    pub const fn timeout_limit(mut self, minutes: u32) -> Self {
        self.timeout_limit = Some(minutes);
        self
    }

    /// The payment page language, instead of the configured `PAYTR_LANG`.
    #[must_use]
    pub const fn lang(mut self, lang: Lang) -> Self {
        self.lang = Some(lang);
        self
    }

    /// The order id.
    #[must_use]
    pub const fn merchant_oid(&self) -> &MerchantOid {
        &self.merchant_oid
    }

    /// The amount.
    #[must_use]
    pub const fn payment_amount(&self) -> Money {
        self.payment_amount
    }

    /// Check every field against PayTR's documented limits.
    ///
    /// # Errors
    ///
    /// The first [`Error::Validation`] found.
    pub fn validate(&self) -> Result<()> {
        validate_email(&self.email)?;
        validate_public_ip(self.user_ip)?;

        if self.payment_amount.is_zero() {
            return Err(Error::validation("payment_amount", "must be greater than zero"));
        }

        self.basket.validate()?;
        required_text("user_name", &self.user_name, 60)?;
        required_text("user_address", &self.user_address, 400)?;
        required_text("user_phone", &self.user_phone, 20)?;

        if let Some(url) = &self.ok_url {
            validate_url("merchant_ok_url", url)?;
        }
        if let Some(url) = &self.fail_url {
            validate_url("merchant_fail_url", url)?;
        }

        Ok(())
    }
}

/// A refund of part or all of a payment.
#[derive(Debug, Clone)]
pub struct RefundRequest {
    pub(crate) merchant_oid: MerchantOid,
    pub(crate) amount: Money,
    pub(crate) reference_no: Option<ReferenceNo>,
}

impl RefundRequest {
    /// Refund `amount` of the payment for `merchant_oid`. Sent as `return_amount` with a `.` separator (`11.97`).
    #[must_use]
    pub const fn new(merchant_oid: MerchantOid, amount: Money) -> Self {
        Self {
            merchant_oid,
            amount,
            reference_no: None,
        }
    }

    /// Your own reference for this refund. It is not part of the token and comes back from the status service.
    #[must_use]
    pub fn reference_no(mut self, reference_no: ReferenceNo) -> Self {
        self.reference_no = Some(reference_no);
        self
    }

    /// Check the request.
    ///
    /// # Errors
    ///
    /// [`Error::Validation`] for a zero amount.
    pub fn validate(&self) -> Result<()> {
        if self.amount.is_zero() {
            return Err(Error::validation("return_amount", "must be greater than zero"));
        }

        Ok(())
    }
}

fn required_text(field: &'static str, value: &str, max: usize) -> Result<()> {
    let length = value.chars().count();

    if value.trim().is_empty() {
        return Err(Error::validation(field, "is required"));
    }
    if length > max {
        return Err(Error::validation(field, format!("must be at most {max} characters")));
    }
    if value.chars().any(char::is_control) {
        return Err(Error::validation(field, "must not contain control characters"));
    }

    Ok(())
}

pub(crate) fn validate_url(field: &'static str, url: &str) -> Result<()> {
    required_text(field, url, 400)?;

    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err(Error::validation(field, "must be an absolute http(s) URL"));
    }

    Ok(())
}

/// PayTR needs the customer's public IP. A loopback, private, link-local or unspecified address means the app sits
/// behind a proxy it does not trust yet, or runs on a developer machine.
fn validate_public_ip(ip: IpAddr) -> Result<()> {
    let local = match ip {
        IpAddr::V4(ip) => {
            ip.is_loopback() || ip.is_private() || ip.is_link_local() || ip.is_unspecified() || ip.is_broadcast()
        }
        IpAddr::V6(ip) => {
            ip.is_loopback()
                || ip.is_unspecified()
                || ip.is_unique_local()
                || ip.is_unicast_link_local()
                || ip
                    .to_ipv4_mapped()
                    .is_some_and(|v4| v4.is_loopback() || v4.is_private())
        }
    };

    if local {
        return Err(Error::validation(
            "user_ip",
            format!(
                "{ip} is not a public address: PayTR needs the customer's public IP (behind a proxy, configure trusted \
                 proxies; on a local machine, send your own public IP)"
            ),
        ));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(ip: &str) -> PaymentRequest {
        PaymentRequest::new(
            MerchantOid::new("A1").unwrap(),
            "buyer@example.com",
            ip.parse().unwrap(),
            Money::from_minor(100),
            Basket::new().item("A", Money::from_minor(100), 1),
        )
        .customer("Ada", "Street 1", "0555")
    }

    #[test]
    fn local_addresses_are_refused() {
        for ip in [
            "127.0.0.1",
            "10.0.0.5",
            "192.168.1.2",
            "172.16.0.1",
            "::1",
            "fd00::1",
            "0.0.0.0",
        ] {
            let error = request(ip).validate().unwrap_err();
            assert!(matches!(error, Error::Validation { field: "user_ip", .. }), "{ip}");
        }
        assert!(request("203.0.113.10").validate().is_ok());
        assert!(request("2001:db8::1").validate().is_ok());
    }

    #[test]
    fn instalment_bounds() {
        assert!(request("203.0.113.10").max_installment(0).is_ok());
        assert!(request("203.0.113.10").max_installment(1).is_err());
        assert!(request("203.0.113.10").max_installment(12).is_ok());
        assert!(request("203.0.113.10").max_installment(13).is_err());
    }

    #[test]
    fn customer_fields_are_required_and_bounded() {
        let base = request("203.0.113.10");
        assert!(base.clone().customer("", "a", "b").validate().is_err());
        assert!(base.clone().customer("a".repeat(61), "a", "b").validate().is_err());
        assert!(base.clone().customer("Çağrı Öztürk", "a", "b").validate().is_ok());
        assert!(base.clone().customer("a", "a", "0".repeat(21)).validate().is_err());
        assert!(base.clone().ok_url("javascript:alert(1)").validate().is_err());
        assert!(base.ok_url("https://shop.example/ok").validate().is_ok());
    }
}
