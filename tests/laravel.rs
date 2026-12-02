//! The Laravel Rust integration: config, provider, migration, callback handler, middleware, events and checkout.
#![cfg(feature = "laravel")]

use std::sync::atomic::{AtomicUsize, Ordering};

use laravel::config::database::ConnectionConfig;
use laravel::event::{self, Event};
use laravel::foundation::ApplicationBuilder;
use laravel::http::Request;
use laravel::prelude::*;
use laravel::testing::prelude::*;
use laravel_paytr::integration::{checkout_html, checkout_json, checkout_redirect};
use laravel_paytr::{
    Basket, Callback, IframeToken, MerchantOid, Money, PaymentFailed, PaymentRequest, PaymentSucceeded, PaytrClient,
    PaytrConfig, PaytrPayment, PaytrServiceProvider, Signer, VerifyPaytrCallback, handle_callback,
};
use serde_json::json;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const MERCHANT_ID: &str = "123456";
const KEY: &str = "laravel-test-key";
const SALT: &str = "laravel-test-salt";

async fn custom_callback(request: Request) -> laravel::Result<String> {
    let callback = request.extension::<Callback>().or_abort(500)?;

    Ok(format!("verified {}", callback.merchant_oid))
}

async fn checkout_page() -> laravel::Result<laravel::view::Html> {
    Ok(checkout_html(&IframeToken::new("abc123")?))
}

async fn checkout_api() -> laravel::Result<laravel::http::Json<laravel_paytr::integration::CheckoutPayload>> {
    Ok(checkout_json(&IframeToken::new("abc123")?))
}

async fn checkout_full_page() -> laravel::Result<laravel::http::Redirect> {
    Ok(checkout_redirect(&IframeToken::new("abc123")?))
}

fn configure() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(PaytrServiceProvider);
        })
        .with_config(|config, _| {
            let mut connection = ConnectionConfig::new("sqlite::memory:");
            connection.max_connections = 1;
            config.database.default = "app".into();
            config.database.add_connection("app", connection);
        })
        .with_routing(|routing, _| {
            routing.api(|route| {
                route.post("/paytr/callback", handle_callback);
                route
                    .post("/paytr/custom", custom_callback)
                    .middleware(VerifyPaytrCallback);
                route.get("/checkout/html", checkout_page);
                route.get("/checkout/json", checkout_api);
                route.get("/checkout/redirect", checkout_full_page);
            });
        })
        .with_envs([
            ("PAYTR_MERCHANT_ID", MERCHANT_ID),
            ("PAYTR_MERCHANT_KEY", KEY),
            ("PAYTR_MERCHANT_SALT", SALT),
            ("PAYTR_OK_URL", "https://shop.example/ok"),
            ("PAYTR_FAIL_URL", "https://shop.example/fail"),
        ])
}

async fn migrated(app: Application) -> Application {
    app.command("migrate").await.assert_successful();

    app
}

async fn app() -> Application {
    migrated(configure().create()).await
}

fn callback_form(oid: &str, status: &str, total: &str) -> Vec<(&'static str, String)> {
    let hash = Signer::new(MERCHANT_ID, KEY, SALT).callback_hash(oid, status, total);
    let mut form = vec![
        ("merchant_oid", oid.to_owned()),
        ("status", status.to_owned()),
        ("total_amount", total.to_owned()),
        ("hash", hash),
        ("payment_type", "card".to_owned()),
        ("test_mode", "1".to_owned()),
    ];

    if status == "success" {
        form.push(("payment_amount", "3456".to_owned()));
        form.push(("currency", "TL".to_owned()));
    } else {
        form.push(("failed_reason_code", "2".to_owned()));
        form.push(("failed_reason_msg", "Kimlik dogrulama basarisiz".to_owned()));
    }

    form
}

async fn payments(app: &Application) -> Vec<PaytrPayment> {
    app.scope(async || Ok::<_, laravel::Error>(PaytrPayment::query().get().await?))
        .await
        .unwrap()
}

#[laravel::test]
async fn the_config_section_reads_the_environment_and_hides_secrets() {
    let app = configure()
        .with_envs([
            ("PAYTR_TEST_MODE", "true"),
            ("PAYTR_DEBUG", "true"),
            ("PAYTR_TIMEOUT_LIMIT", "15"),
            ("PAYTR_LANG", "en"),
        ])
        .create();

    let section = app.config().section::<PaytrConfig>().clone();
    let settings = section.settings().unwrap();

    assert_eq!(settings.merchant_id, MERCHANT_ID);
    assert_eq!(settings.merchant_key.expose(), KEY);
    assert!(settings.test_mode);
    assert!(settings.debug);
    assert_eq!(settings.timeout_limit, 15);
    assert_eq!(settings.lang, laravel_paytr::Lang::En);
    assert_eq!(settings.ok_url.as_deref(), Some("https://shop.example/ok"));

    for debug in [format!("{section:?}"), format!("{settings:?}")] {
        assert!(!debug.contains(KEY), "{debug}");
        assert!(!debug.contains(SALT), "{debug}");
    }
}

#[laravel::test]
async fn the_config_section_has_defaults() {
    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_providers(|providers| {
            providers.add(PaytrServiceProvider);
        })
        .create();

    let settings = app.config().section::<PaytrConfig>().settings().unwrap();

    assert!(!settings.test_mode);
    assert!(!settings.debug);
    assert_eq!(settings.timeout_limit, 30);
    assert_eq!(settings.base_url, "https://www.paytr.com");
    assert_eq!(settings.http_timeout.as_secs(), 60);
    assert!(!settings.is_configured());
}

#[laravel::test]
async fn booting_fails_on_an_invalid_setting() {
    let app = configure().with_env("PAYTR_MERCHANT_ID", "12ab").create();

    assert!(app.boot().await.is_err());

    let app = configure().with_env("PAYTR_LANG", "de").create();

    assert!(app.boot().await.is_err());
}

#[laravel::test]
async fn the_migration_creates_the_payments_table() {
    let app = app().await;

    app.assert_database_count("paytr_payments", 0).await;
}

#[laravel::test]
async fn a_valid_callback_answers_ok_records_once_and_fires_the_event() {
    let app = app().await;

    app.scope(async || {
        let events = event::fake();

        app.post("/api/paytr/callback")
            .form(callback_form("ORDER1", "success", "3456"))
            .await
            .assert_ok()
            .assert_see("OK");

        events.assert_dispatched_times::<PaymentSucceeded>(1);
        events.assert_not_dispatched::<PaymentFailed>();
        events.assert_dispatched_where::<PaymentSucceeded>(|event| {
            event.callback.merchant_oid.as_str() == "ORDER1"
                && event.callback.total_amount == Money::from_minor(3456)
                && event.callback.test_mode
        });

        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();

    let rows = payments(&app).await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].merchant_oid, "ORDER1");
    assert!(rows[0].is_success());
    assert_eq!(rows[0].total_amount, 3456);
    assert_eq!(rows[0].payment_amount, Some(3456));
    assert_eq!(rows[0].currency.as_deref(), Some("TL"));
    assert_eq!(rows[0].payment_type.as_deref(), Some("card"));
    assert!(rows[0].test_mode);
}

#[laravel::test]
async fn the_response_is_plain_text_ok() {
    let app = app().await;

    let response = app
        .post("/api/paytr/callback")
        .form(callback_form("ORDER9", "success", "3456"))
        .await;

    response.assert_ok();
    assert_eq!(response.text(), "OK");
    assert!(
        response
            .header("content-type")
            .unwrap_or_default()
            .starts_with("text/plain")
    );
}

#[laravel::test]
async fn a_repeated_callback_answers_ok_without_firing_again() {
    let app = app().await;

    app.scope(async || {
        let events = event::fake();

        for _ in 0..3 {
            let response = app
                .post("/api/paytr/callback")
                .form(callback_form("ORDER2", "success", "3456"))
                .await;
            response.assert_ok();
            assert_eq!(response.text(), "OK");
        }

        // A late "failed" for an order that already succeeded changes nothing either.
        app.post("/api/paytr/callback")
            .form(callback_form("ORDER2", "failed", "3456"))
            .await
            .assert_ok();

        events.assert_dispatched_times::<PaymentSucceeded>(1);
        events.assert_not_dispatched::<PaymentFailed>();

        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();

    let rows = payments(&app).await;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].status, "success");
}

#[laravel::test]
async fn a_failed_payment_fires_payment_failed() {
    let app = app().await;

    app.scope(async || {
        let events = event::fake();

        app.post("/api/paytr/callback")
            .form(callback_form("ORDER3", "failed", "3456"))
            .await
            .assert_ok();

        events.assert_not_dispatched::<PaymentSucceeded>();
        events.assert_dispatched_where::<PaymentFailed>(|event| {
            event.callback.failed_reason_code == Some(laravel_paytr::FailedReason::AuthenticationFailed)
                && event.callback.failed_reason_msg.as_deref() == Some("Kimlik dogrulama basarisiz")
        });

        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();

    let rows = payments(&app).await;
    assert_eq!(rows[0].status, "failed");
    assert_eq!(rows[0].failed_reason_code.as_deref(), Some("2"));
}

#[laravel::test]
async fn total_amount_above_payment_amount_is_accepted() {
    let app = app().await;

    app.scope(async || {
        let events = event::fake();

        app.post("/api/paytr/callback")
            .form(callback_form("ORDER4", "success", "3700"))
            .await
            .assert_ok();

        events.assert_dispatched_where::<PaymentSucceeded>(|event| {
            event.callback.total_amount.minor() == 3700
                && event.callback.payment_amount == Some(Money::from_minor(3456))
        });

        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();

    assert_eq!(payments(&app).await[0].total_amount, 3700);
}

#[laravel::test]
async fn an_invalid_hash_is_refused_without_recording_or_firing() {
    let app = app().await;

    app.scope(async || {
        let events = event::fake();

        let mut forged = callback_form("ORDER5", "success", "3456");
        forged[2].1 = "1".to_owned();
        let response = app.post("/api/paytr/callback").form(forged).await;
        response.assert_status(400);
        assert_ne!(response.text(), "OK");

        let mut wrong = callback_form("ORDER5", "success", "3456");
        wrong[3].1 = Signer::new(MERCHANT_ID, KEY, "wrong-salt").callback_hash("ORDER5", "success", "3456");
        app.post("/api/paytr/callback").form(wrong).await.assert_status(400);

        app.post("/api/paytr/callback")
            .form([("merchant_oid", "ORDER5"), ("status", "success")])
            .await
            .assert_status(400);

        events.assert_nothing_dispatched();

        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();

    assert!(payments(&app).await.is_empty());
}

static FAILING_LISTENER_CALLS: AtomicUsize = AtomicUsize::new(0);

#[laravel::test]
async fn a_failing_listener_rolls_back_so_the_retry_fires_again() {
    let app = migrated(
        configure()
            .with_events(|events, _| {
                events.listen(async |_event: Event<PaymentSucceeded>| -> laravel::Result<()> {
                    if FAILING_LISTENER_CALLS.fetch_add(1, Ordering::SeqCst) == 0 {
                        return Err(laravel::Error::msg("the order service is down"));
                    }

                    Ok(())
                });
            })
            .create(),
    )
    .await;

    app.post("/api/paytr/callback")
        .form(callback_form("ORDER6", "success", "3456"))
        .await
        .assert_server_error();
    assert!(payments(&app).await.is_empty());

    // PayTR retries: this time the listener succeeds and the payment is recorded.
    app.post("/api/paytr/callback")
        .form(callback_form("ORDER6", "success", "3456"))
        .await
        .assert_ok();
    // A further repeat does not reach the listener.
    app.post("/api/paytr/callback")
        .form(callback_form("ORDER6", "success", "3456"))
        .await
        .assert_ok();

    assert_eq!(FAILING_LISTENER_CALLS.load(Ordering::SeqCst), 2);
    assert_eq!(payments(&app).await.len(), 1);
}

#[laravel::test]
async fn the_middleware_verifies_and_hands_the_callback_to_the_handler() {
    let app = app().await;

    app.post("/api/paytr/custom")
        .form(callback_form("ORDER7", "success", "3456"))
        .await
        .assert_ok()
        .assert_see("verified ORDER7");

    let mut forged = callback_form("ORDER7", "failed", "3456");
    forged[1].1 = "success".to_owned();
    app.post("/api/paytr/custom").form(forged).await.assert_status(400);
}

#[laravel::test]
async fn the_checkout_helpers_render_the_iframe_json_and_redirect() {
    let app = app().await;

    app.get("/api/checkout/html")
        .await
        .assert_ok()
        .assert_see_html("<script src=\"https://www.paytr.com/js/iframeResizer.min.js\"></script>")
        .assert_see_html("src=\"https://www.paytr.com/odeme/guvenli/abc123\"");

    app.get("/api/checkout/json").await.assert_ok().assert_json(json!({
        "token": "abc123",
        "iframe_url": "https://www.paytr.com/odeme/guvenli/abc123",
        "resizer_script_url": "https://www.paytr.com/js/iframeResizer.min.js",
        "iframe_id": "paytriframe",
    }));

    app.get("/api/checkout/redirect")
        .await
        .assert_redirect_to("https://www.paytr.com/odeme/guvenli/abc123");
}

#[laravel::test]
async fn the_singleton_gets_a_token_through_the_framework_http_client() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/odeme/api/get-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"status": "success", "token": "tok123"})))
        .expect(1)
        .mount(&server)
        .await;

    let app = configure().with_env("PAYTR_BASE_URL", server.uri()).create();

    let token = app
        .scope(async || {
            let client = laravel::resolve::<PaytrClient>().await?;
            let request = PaymentRequest::new(
                MerchantOid::new("ORDER8")?,
                "buyer@example.com",
                "203.0.113.10".parse().unwrap(),
                Money::parse("10.00")?,
                Basket::new().item("Item", Money::parse("10.00")?, 1),
            )
            .customer("Ada", "Street 1", "0555");

            client
                .get_token(&request)
                .await
                .map_err(|error| laravel::Error::new(500, error))
        })
        .await
        .unwrap();

    assert_eq!(token.as_str(), "tok123");
}
