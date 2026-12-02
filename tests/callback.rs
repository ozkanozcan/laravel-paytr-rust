//! Callback verification in the core, without the framework.

use laravel_paytr::{CallbackForm, Currency, Error, FailedReason, Money, PaymentStatus, PaymentType, Signer};

fn signer() -> Signer {
    Signer::new("123456", "callback-key", "callback-salt")
}

fn body(oid: &str, status: &str, total: &str, extra: &str) -> String {
    let hash = signer().callback_hash(oid, status, total);
    let encoded: String = form_urlencoded::Serializer::new(String::new())
        .append_pair("merchant_oid", oid)
        .append_pair("status", status)
        .append_pair("total_amount", total)
        .append_pair("hash", &hash)
        .finish();

    format!("{encoded}{extra}")
}

#[test]
fn a_valid_success_callback_is_parsed() {
    let form = CallbackForm::from_urlencoded(
        body(
            "ORDER1",
            "success",
            "3456",
            "&payment_amount=3456&currency=TL&payment_type=card&test_mode=1",
        )
        .as_bytes(),
    )
    .unwrap();
    let callback = form.verify(&signer()).unwrap();

    assert_eq!(callback.merchant_oid.as_str(), "ORDER1");
    assert_eq!(callback.status, PaymentStatus::Success);
    assert_eq!(callback.total_amount, Money::from_minor(3456));
    assert_eq!(callback.payment_amount, Some(Money::from_minor(3456)));
    assert_eq!(callback.currency, Some(Currency::Tl));
    assert_eq!(callback.payment_type, Some(PaymentType::Card));
    assert!(callback.test_mode);
    assert!(callback.is_success());
}

#[test]
fn total_amount_above_payment_amount_is_accepted() {
    let form = CallbackForm::from_urlencoded(
        body(
            "ORDER1",
            "success",
            "3600",
            "&payment_amount=3456&currency=TL&payment_type=card",
        )
        .as_bytes(),
    )
    .unwrap();
    let callback = form.verify(&signer()).unwrap();

    assert_eq!(callback.total_amount.minor(), 3600);
    assert_eq!(callback.payment_amount.unwrap().minor(), 3456);
}

#[test]
fn a_failed_callback_carries_the_reason() {
    let form = CallbackForm::from_urlencoded(
        body(
            "ORDER1",
            "failed",
            "3456",
            "&failed_reason_code=6&failed_reason_msg=M%C3%BC%C5%9Fteri+vazge%C3%A7ti&payment_type=card&test_mode=0",
        )
        .as_bytes(),
    )
    .unwrap();
    let callback = form.verify(&signer()).unwrap();

    assert_eq!(callback.status, PaymentStatus::Failed);
    assert_eq!(callback.failed_reason_code, Some(FailedReason::CustomerAbandoned));
    assert_eq!(callback.failed_reason_msg.as_deref(), Some("Müşteri vazgeçti"));
    assert!(!callback.test_mode);
    assert_eq!(FailedReason::from_code("42"), FailedReason::Other("42".to_owned()));
}

#[test]
fn a_tampered_field_fails_the_hash() {
    let tampered = body("ORDER1", "failed", "3456", "").replace("status=failed", "status=success");

    let form = CallbackForm::from_urlencoded(tampered.as_bytes()).unwrap();
    assert!(matches!(form.verify(&signer()), Err(Error::InvalidHash)));

    let amount = body("ORDER1", "success", "3456", "").replace("total_amount=3456", "total_amount=1");
    let form = CallbackForm::from_urlencoded(amount.as_bytes()).unwrap();
    assert!(matches!(form.verify(&signer()), Err(Error::InvalidHash)));
}

#[test]
fn a_wrong_key_or_garbage_hash_fails() {
    let form = CallbackForm::from_urlencoded(body("ORDER1", "success", "3456", "").as_bytes()).unwrap();

    assert!(matches!(
        form.verify(&Signer::new("123456", "other-key", "callback-salt")),
        Err(Error::InvalidHash)
    ));

    for hash in ["", "not base64!", "AAAA", "%00"] {
        let form = CallbackForm::from_pairs([
            ("merchant_oid", "ORDER1"),
            ("status", "success"),
            ("total_amount", "3456"),
            ("hash", hash),
        ])
        .unwrap();
        assert!(matches!(form.verify(&signer()), Err(Error::InvalidHash)), "{hash:?}");
    }
}

#[test]
fn missing_or_repeated_fields_are_refused() {
    let form = CallbackForm::from_urlencoded(b"merchant_oid=ORDER1&status=success&total_amount=1").unwrap();
    assert!(matches!(form.verify(&signer()), Err(Error::InvalidCallback(_))));

    let repeated = format!("{}&status=failed", body("ORDER1", "success", "3456", ""));
    assert!(matches!(
        CallbackForm::from_urlencoded(repeated.as_bytes()),
        Err(Error::InvalidCallback(_))
    ));
}

#[test]
fn a_correctly_signed_but_malformed_callback_is_refused() {
    for (oid, status, total) in [
        ("ORDER1", "pending", "3456"),
        ("ORDER-1", "success", "3456"),
        ("ORDER1", "success", "34.56"),
    ] {
        let form = CallbackForm::from_urlencoded(body(oid, status, total, "").as_bytes()).unwrap();
        assert!(
            matches!(form.verify(&signer()), Err(Error::InvalidCallback(_))),
            "{oid} {status} {total}"
        );
    }
}
