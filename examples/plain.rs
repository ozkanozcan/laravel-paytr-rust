//! The core without the framework: build a get-token form and verify a callback, offline.
//!
//! ```shell
//! cargo run --example plain --no-default-features
//! ```
//!
//! With real test credentials in the environment, `PaytrClient::get_token` sends the same form to PayTR.

use laravel_paytr::{Basket, CallbackForm, MerchantOid, Money, PaymentRequest, PaytrClient, Settings};

fn main() -> Result<(), laravel_paytr::Error> {
    let mut settings = Settings::new("123456", "dummy-merchant-key", "dummy-merchant-salt");
    settings.test_mode = true;
    settings.ok_url = Some("https://shop.example/orders/ORDER42".to_owned());
    settings.fail_url = Some("https://shop.example/cart".to_owned());

    let client = PaytrClient::new(settings)?;

    let request = PaymentRequest::new(
        MerchantOid::new("ORDER42")?,
        "buyer@example.com",
        "203.0.113.10"
            .parse()
            .map_err(|_| laravel_paytr::Error::Config("bad ip".to_owned()))?,
        Money::parse("84.50")?,
        Basket::new()
            .item("Sample product", Money::parse("18.00")?, 1)
            .item("Pen", Money::parse("33.25")?, 2),
    )
    .customer("Ada Yilmaz", "Sample street 1, Istanbul", "05555555555")
    .max_installment(6)?;

    for (field, value) in client.token_form(&request)? {
        println!("{field} = {value}");
    }

    // PayTR's callback, signed with the same dummy credentials.
    let hash = client.signer().callback_hash("ORDER42", "success", "8450");
    let form = CallbackForm::from_pairs([
        ("merchant_oid", "ORDER42"),
        ("status", "success"),
        ("total_amount", "8450"),
        ("hash", hash.as_str()),
    ])?;
    let callback = client.verify_callback(&form)?;

    println!(
        "callback for {} verified: {} {}",
        callback.merchant_oid, callback.status, callback.total_amount
    );

    Ok(())
}
