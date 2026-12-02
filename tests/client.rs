//! The core client against a wiremock PayTR.

use std::collections::HashMap;

use laravel_paytr::{
    Basket, Currency, Error, Lang, MerchantOid, Money, PaymentRequest, PaytrClient, ReferenceNo, RefundErrorCode,
    RefundRequest, Settings, Signer, StatusErrorCode,
};
use serde_json::json;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const KEY: &str = "client-secret-key";
const SALT: &str = "client-secret-salt";

fn settings(server: &MockServer) -> Settings {
    let mut settings = Settings::new("123456", KEY, SALT);
    settings.base_url = server.uri();
    settings.ok_url = Some("https://shop.example/ok".to_owned());
    settings.fail_url = Some("https://shop.example/fail".to_owned());
    settings
}

fn client(server: &MockServer) -> PaytrClient {
    PaytrClient::new(settings(server)).unwrap()
}

fn oid(value: &str) -> MerchantOid {
    MerchantOid::new(value).unwrap()
}

fn payment() -> PaymentRequest {
    PaymentRequest::new(
        oid("ORDER42"),
        "buyer@example.com",
        "203.0.113.10".parse().unwrap(),
        Money::parse("84.50").unwrap(),
        Basket::new()
            .item("Sample product", Money::parse("18.00").unwrap(), 1)
            .item("Pen", Money::parse("33.25").unwrap(), 2),
    )
    .customer("Ada Yılmaz", "Atatürk Cd. 1, İstanbul", "05555555555")
}

async fn reply(server: &MockServer, endpoint: &str, body: serde_json::Value) {
    Mock::given(method("POST"))
        .and(path(endpoint))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
}

async fn sent_form(server: &MockServer) -> HashMap<String, String> {
    let requests = server.received_requests().await.unwrap();
    let request = requests.last().expect("a request");

    assert_eq!(
        request.headers.get("content-type").unwrap().to_str().unwrap(),
        "application/x-www-form-urlencoded"
    );

    form_urlencoded::parse(&request.body).into_owned().collect()
}

#[tokio::test]
async fn get_token_sends_the_documented_form_and_returns_the_token() {
    let server = MockServer::start().await;
    reply(
        &server,
        "/odeme/api/get-token",
        json!({"status": "success", "token": "28cc613c3d7633cfa4ed"}),
    )
    .await;

    let token = client(&server).get_token(&payment()).await.unwrap();

    assert_eq!(token.as_str(), "28cc613c3d7633cfa4ed");
    assert_eq!(
        token.payment_url(),
        "https://www.paytr.com/odeme/guvenli/28cc613c3d7633cfa4ed"
    );

    let form = sent_form(&server).await;
    assert_eq!(form["merchant_id"], "123456");
    assert_eq!(form["user_ip"], "203.0.113.10");
    assert_eq!(form["merchant_oid"], "ORDER42");
    assert_eq!(form["payment_amount"], "8450");
    assert_eq!(form["currency"], "TL");
    assert_eq!(form["no_installment"], "0");
    assert_eq!(form["max_installment"], "0");
    assert_eq!(form["test_mode"], "0");
    assert_eq!(form["debug_on"], "0");
    assert_eq!(form["timeout_limit"], "30");
    assert_eq!(form["lang"], "tr");
    assert_eq!(form["merchant_ok_url"], "https://shop.example/ok");
    assert_eq!(form["merchant_fail_url"], "https://shop.example/fail");
    assert_eq!(form["user_name"], "Ada Yılmaz");
    assert_eq!(
        form["user_basket"],
        Basket::new()
            .item("Sample product", Money::parse("18.00").unwrap(), 1)
            .item("Pen", Money::parse("33.25").unwrap(), 2)
            .encode()
    );
    assert!(!form.values().any(|value| value.contains(KEY) || value.contains(SALT)));

    // The token covers exactly the documented fields, as sent.
    let expected = Signer::new("123456", KEY, SALT).get_token(&laravel_paytr::TokenFields {
        user_ip: &form["user_ip"],
        merchant_oid: &form["merchant_oid"],
        email: &form["email"],
        payment_amount: &form["payment_amount"],
        user_basket: &form["user_basket"],
        no_installment: &form["no_installment"],
        max_installment: &form["max_installment"],
        currency: &form["currency"],
        test_mode: &form["test_mode"],
    });
    assert_eq!(form["paytr_token"], expected);
}

#[tokio::test]
async fn per_request_options_and_test_mode_are_sent() {
    let server = MockServer::start().await;
    reply(
        &server,
        "/odeme/api/get-token",
        json!({"status": "success", "token": "abc"}),
    )
    .await;

    let mut settings = settings(&server);
    settings.test_mode = true;
    settings.debug = true;
    let client = PaytrClient::new(settings).unwrap();

    let request = payment()
        .currency(Currency::Eur)
        .no_installment(true)
        .max_installment(6)
        .unwrap()
        .timeout_limit(10)
        .lang(Lang::En)
        .ok_url("https://shop.example/thanks");
    client.get_token(&request).await.unwrap();

    let form = sent_form(&server).await;
    assert_eq!(form["currency"], "EUR");
    assert_eq!(form["no_installment"], "1");
    assert_eq!(form["max_installment"], "6");
    assert_eq!(form["timeout_limit"], "10");
    assert_eq!(form["lang"], "en");
    assert_eq!(form["test_mode"], "1");
    assert_eq!(form["debug_on"], "1");
    assert_eq!(form["merchant_ok_url"], "https://shop.example/thanks");
}

#[tokio::test]
async fn a_failed_get_token_carries_paytrs_reason() {
    let server = MockServer::start().await;
    reply(
        &server,
        "/odeme/api/get-token",
        json!({"status": "failed", "reason": "Zorunlu alan degeri gecersiz: merchant_id"}),
    )
    .await;

    let error = client(&server).get_token(&payment()).await.unwrap_err();

    assert!(matches!(&error, Error::TokenRejected { reason } if reason.contains("merchant_id")));
    assert!(!error.to_string().contains(KEY));
}

#[tokio::test]
async fn unsafe_or_unknown_answers_are_refused() {
    let server = MockServer::start().await;
    reply(
        &server,
        "/odeme/api/get-token",
        json!({"status": "success", "token": "\"><script>"}),
    )
    .await;
    assert!(matches!(
        client(&server).get_token(&payment()).await,
        Err(Error::InvalidResponse(_))
    ));

    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(500).set_body_string("oops"))
        .mount(&server)
        .await;
    assert!(matches!(
        client(&server).get_token(&payment()).await,
        Err(Error::InvalidResponse(_))
    ));

    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_string("<html>"))
        .mount(&server)
        .await;
    assert!(matches!(
        client(&server).status(&oid("ORDER42")).await,
        Err(Error::InvalidResponse(_))
    ));
}

#[tokio::test]
async fn invalid_requests_are_refused_before_sending() {
    let server = MockServer::start().await;
    let client = client(&server);

    let cases = [
        PaymentRequest::new(
            oid("ORDER42"),
            "çağrı@example.com",
            "203.0.113.10".parse().unwrap(),
            Money::from_minor(100),
            Basket::new().item("A", Money::from_minor(100), 1),
        )
        .customer("A", "B", "C"),
        PaymentRequest::new(
            oid("ORDER42"),
            "buyer@example.com",
            "127.0.0.1".parse().unwrap(),
            Money::from_minor(100),
            Basket::new().item("A", Money::from_minor(100), 1),
        )
        .customer("A", "B", "C"),
        PaymentRequest::new(
            oid("ORDER42"),
            "buyer@example.com",
            "203.0.113.10".parse().unwrap(),
            Money::ZERO,
            Basket::new().item("A", Money::from_minor(100), 1),
        )
        .customer("A", "B", "C"),
        PaymentRequest::new(
            oid("ORDER42"),
            "buyer@example.com",
            "203.0.113.10".parse().unwrap(),
            Money::from_minor(100),
            Basket::new(),
        )
        .customer("A", "B", "C"),
        payment().customer("", "B", "C"),
    ];

    for request in cases {
        assert!(matches!(
            client.get_token(&request).await,
            Err(Error::Validation { .. })
        ));
    }

    assert!(MerchantOid::new("ORDER_42").is_err());
    assert!(payment().max_installment(1).is_err());
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn missing_credentials_or_urls_are_reported() {
    let server = MockServer::start().await;

    let mut no_key = settings(&server);
    no_key.merchant_key = laravel_paytr::Secret::default();
    let client = PaytrClient::new(no_key).unwrap();
    assert!(matches!(client.get_token(&payment()).await, Err(Error::NotConfigured)));
    assert!(matches!(client.status(&oid("A")).await, Err(Error::NotConfigured)));

    let mut no_urls = settings(&server);
    no_urls.ok_url = None;
    let client = PaytrClient::new(no_urls).unwrap();
    assert!(matches!(
        client.get_token(&payment()).await,
        Err(Error::Validation {
            field: "merchant_ok_url",
            ..
        })
    ));

    let mut bad = Settings::new("12a", KEY, SALT);
    assert!(matches!(PaytrClient::new(bad.clone()), Err(Error::Config(_))));
    bad.merchant_id = "1".to_owned();
    bad.base_url = "http://paytr.example".to_owned();
    assert!(matches!(PaytrClient::new(bad), Err(Error::Config(_))));
}

#[tokio::test]
async fn refund_without_reference_signs_the_decimal_amount() {
    let server = MockServer::start().await;
    reply(
        &server,
        "/odeme/iade",
        json!({"status": "success", "is_test": 1, "merchant_oid": "ORDER42", "return_amount": "11.97"}),
    )
    .await;

    let refund = client(&server)
        .refund(&RefundRequest::new(oid("ORDER42"), Money::parse("11.97").unwrap()))
        .await
        .unwrap();

    assert_eq!(refund.merchant_oid, "ORDER42");
    assert_eq!(refund.return_amount, Some(Money::from_minor(1197)));
    assert!(refund.is_test);
    assert_eq!(refund.reference_no, None);

    let form = sent_form(&server).await;
    assert_eq!(form["return_amount"], "11.97");
    assert!(!form.contains_key("reference_no"));
    assert_eq!(
        form["paytr_token"],
        Signer::new("123456", KEY, SALT).refund("ORDER42", "11.97")
    );
}

#[tokio::test]
async fn refund_with_reference_keeps_it_out_of_the_token() {
    let server = MockServer::start().await;
    reply(
        &server,
        "/odeme/iade",
        json!({"status": "success", "is_test": "0", "merchant_oid": "ORDER42", "return_amount": "10.00", "reference_no": "REF1"}),
    )
    .await;

    let request =
        RefundRequest::new(oid("ORDER42"), Money::from_major(10)).reference_no(ReferenceNo::new("REF1").unwrap());
    let refund = client(&server).refund(&request).await.unwrap();

    assert_eq!(refund.reference_no.as_deref(), Some("REF1"));
    assert!(!refund.is_test);

    let form = sent_form(&server).await;
    assert_eq!(form["reference_no"], "REF1");
    assert_eq!(form["return_amount"], "10.00");
    assert_eq!(
        form["paytr_token"],
        Signer::new("123456", KEY, SALT).refund("ORDER42", "10.00")
    );

    assert!(ReferenceNo::new("REF-1").is_err());
    assert!(ReferenceNo::new("R".repeat(65)).is_err());
}

#[tokio::test]
async fn refund_errors_are_typed() {
    let server = MockServer::start().await;
    reply(
        &server,
        "/odeme/iade",
        json!({"status": "error", "err_no": "009", "err_msg": "Toplam iade tutari odeme tutarindan fazla olamaz"}),
    )
    .await;

    let error = client(&server)
        .refund(&RefundRequest::new(oid("ORDER42"), Money::from_major(500)))
        .await
        .unwrap_err();

    assert!(matches!(
        error,
        Error::Refund {
            code: RefundErrorCode::ExceedsPayment,
            ..
        }
    ));
    assert!(!error.is_outcome_unknown());
    assert!(
        client(&server)
            .refund(&RefundRequest::new(oid("ORDER42"), Money::ZERO))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn status_is_parsed_leniently() {
    let server = MockServer::start().await;
    reply(
        &server,
        "/odeme/durum-sorgu",
        json!({
            "status": "success",
            "payment_amount": "10,8",
            "payment_total": "11.50",
            "currency": "TL",
            "net_tutar": "9.76",
            "kesinti_tutari": "0.24",
            "taksit": 3,
            "test_mode": "1",
            "returns": [
                {"return_amount": "1", "return_date": "2021-03-25 23:45:22", "reference_no": "111111111111111"},
                {"return_amount": 2.5}
            ]
        }),
    )
    .await;

    let report = client(&server).status(&oid("ORDER42")).await.unwrap();

    assert_eq!(report.payment_amount(), Some(Money::from_minor(1080)));
    assert_eq!(report.payment_total(), Some(Money::from_minor(1150)));
    assert_eq!(report.currency.as_deref(), Some("TL"));
    assert_eq!(report.taksit.as_deref(), Some("3"));
    assert_eq!(report.returns.len(), 2);
    assert_eq!(report.returns[0].reference_no.as_deref(), Some("111111111111111"));
    assert_eq!(report.refunded(), Some(Money::from_minor(350)));

    let form = sent_form(&server).await;
    assert_eq!(form["paytr_token"], Signer::new("123456", KEY, SALT).status("ORDER42"));
}

#[tokio::test]
async fn status_errors_are_typed() {
    let server = MockServer::start().await;
    reply(
        &server,
        "/odeme/durum-sorgu",
        json!({"status": "error", "err_no": "004", "err_msg": "merchant_oid ile basarili odeme bulunamadi"}),
    )
    .await;

    let error = client(&server).status(&oid("ORDER42")).await.unwrap_err();

    assert!(matches!(
        error,
        Error::Status {
            code: StatusErrorCode::NotFound,
            ..
        }
    ));
}

#[tokio::test]
async fn a_slow_answer_is_a_timeout_with_an_unknown_outcome() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"status": "success"}))
                .set_delay(std::time::Duration::from_millis(500)),
        )
        .mount(&server)
        .await;

    let mut settings = settings(&server);
    settings.http_timeout = std::time::Duration::from_millis(50);
    let error = PaytrClient::new(settings)
        .unwrap()
        .refund(&RefundRequest::new(oid("ORDER42"), Money::from_major(1)))
        .await
        .unwrap_err();

    assert!(matches!(error, Error::Timeout));
    assert!(error.is_outcome_unknown());
}

#[test]
fn debug_output_never_shows_secrets() {
    let settings = Settings::new("123456", KEY, SALT);
    let client = PaytrClient::new(settings.clone()).unwrap();

    for debug in [format!("{settings:?}"), format!("{client:?}")] {
        assert!(!debug.contains(KEY), "{debug}");
        assert!(!debug.contains(SALT), "{debug}");
        assert!(debug.contains("<redacted>"));
    }
}
