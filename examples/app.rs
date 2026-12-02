//! A checkout page and the PayTR callback in a Laravel Rust application.
//!
//! ```shell
//! PAYTR_MERCHANT_ID=... PAYTR_MERCHANT_KEY=... PAYTR_MERCHANT_SALT=... PAYTR_TEST_MODE=true \
//! PAYTR_OK_URL=https://shop.example/thanks PAYTR_FAIL_URL=https://shop.example/cart \
//! cargo run --example app
//! ```

use laravel::Application;
use laravel::container::Inject;
use laravel::event::Event;
use laravel::http::Request;
use laravel_paytr::integration::checkout_html;
use laravel_paytr::{
    Basket, MerchantOid, Money, PaymentRequest, PaymentSucceeded, PaytrClient, PaytrServiceProvider, handle_callback,
};

/// Start a payment for order 42 and show PayTR's iframe.
async fn checkout(client: Inject<PaytrClient>, request: Request) -> laravel::Result<laravel::view::Html> {
    let total = Money::parse("84.50")?;
    let payment = PaymentRequest::new(
        MerchantOid::new("ORDER42")?,
        "buyer@example.com",
        // The client's public IP. Behind a proxy, configure trusted proxies so this is not the proxy's address.
        request.ip(),
        total,
        Basket::new().item("Sample product", total, 1),
    )
    .customer("Ada Yilmaz", "Sample street 1, Istanbul", "05555555555");

    let token = client
        .get_token(&payment)
        .await
        .map_err(|error| laravel::Error::new(502, error))?;

    Ok(checkout_html(&token))
}

#[tokio::main]
async fn main() -> laravel::Result<()> {
    let app = Application::configure()
        .with_providers(|providers| {
            providers.add(PaytrServiceProvider);
        })
        .with_events(|events, _| {
            events.listen(async |event: Event<PaymentSucceeded>| -> laravel::Result<()> {
                // Mark the order paid here, after checking event.callback.total_amount against it.
                tracing::info!(order = %event.callback.merchant_oid, "paid");

                Ok(())
            });
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/checkout", checkout);
            });
            // The callback URL to enter in the PayTR merchant panel: https://your-app/api/paytr/callback
            routing.api(|route| {
                route.post("/paytr/callback", handle_callback);
            });
        })
        .create();

    app.boot().await?;
    println!("Application booted with PayTR support.");

    Ok(())
}
