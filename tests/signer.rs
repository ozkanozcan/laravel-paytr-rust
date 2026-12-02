//! Token and hash vectors produced independently with PHP 8.4
//! (`base64_encode(hash_hmac('sha256', $message, $merchant_key, true))`) from the formulas on https://dev.paytr.com,
//! for fixed dummy credentials.

use laravel_paytr::{Basket, CallbackForm, Error, Money, Signer, TokenFields};

const MERCHANT_ID: &str = "123456";
const KEY: &str = "DUMMYKEYabcdef123";
const SALT: &str = "DUMMYSALTxyz789";
const OID: &str = "ORDER20261202A1";

/// PHP: `base64_encode(json_encode([["Örnek ürün 1", "18.00", 1], ["Kalem", "33.25", 2]]))`.
const PHP_BASKET: &str = "W1siXHUwMGQ2cm5layBcdTAwZmNyXHUwMGZjbiAxIiwiMTguMDAiLDFdLFsiS2FsZW0iLCIzMy4yNSIsMl1d";

fn signer() -> Signer {
    Signer::new(MERCHANT_ID, KEY, SALT)
}

fn basket() -> Basket {
    Basket::new()
        .item("Örnek ürün 1", Money::parse("18.00").unwrap(), 1)
        .item("Kalem", Money::parse("33.25").unwrap(), 2)
}

#[test]
fn the_basket_encodes_like_php_json_encode() {
    assert_eq!(
        basket().to_json(),
        "[[\"\\u00d6rnek \\u00fcr\\u00fcn 1\",\"18.00\",1],[\"Kalem\",\"33.25\",2]]"
    );
    assert_eq!(basket().encode(), PHP_BASKET);
}

#[test]
fn get_token_matches_php() {
    let basket = basket().encode();
    let token = signer().get_token(&TokenFields {
        user_ip: "203.0.113.10",
        merchant_oid: OID,
        email: "buyer@example.com",
        payment_amount: "3456",
        user_basket: &basket,
        no_installment: "0",
        max_installment: "0",
        currency: "TL",
        test_mode: "1",
    });

    assert_eq!(token, "48edq3SHsWzzdL5uAvKe03Z6JRMWOTCgUIvq6fUzqJ8=");
}

#[test]
fn get_token_with_ipv6_and_instalments_matches_php() {
    let token = signer().get_token(&TokenFields {
        user_ip: "2001:db8::1",
        merchant_oid: OID,
        email: "buyer@example.com",
        payment_amount: "100",
        user_basket: PHP_BASKET,
        no_installment: "1",
        max_installment: "6",
        currency: "EUR",
        test_mode: "0",
    });

    assert_eq!(token, "xBT8UxaashPmpQO22ibtUb8yI8ZVL/BTJvROeNkYhe4=");
}

#[test]
fn callback_hashes_match_php() {
    let signer = signer();

    assert_eq!(
        signer.callback_hash(OID, "success", "3456"),
        "8hpACdmzlXwwKOyIeb26WplW3wglkksPH70eEiAL768="
    );
    assert_eq!(
        signer.callback_hash(OID, "failed", "3456"),
        "riR0ADxNFa3zmWzSTNhYD+DaPEf2rWkGlkRg7kzuXH4="
    );
    assert_eq!(
        signer.callback_hash(OID, "success", "3600"),
        "qO0MqafEM0/PKo+qOuEQYd08pwvqPhQCs6m6N/fb5tE="
    );
}

#[test]
fn refund_tokens_match_php() {
    let signer = signer();

    assert_eq!(
        signer.refund(OID, &Money::parse("11.97").unwrap().to_decimal_string()),
        "43qC/Y73w3enKrjCxpmCVeaBQbHVHPkbDjkVsYQfwqw="
    );
    assert_eq!(
        signer.refund(OID, &Money::from_major(10).to_decimal_string()),
        "sj5Ns9E3HjV5PPszHiTqJ/qtInA45ZPQsQS9DCnARjQ="
    );
}

#[test]
fn status_token_matches_php() {
    assert_eq!(signer().status(OID), "nKNTSgxoI4hNgL700jpiEUjd//rhY103pZRePl6vcIY=");
}

#[test]
fn a_php_signed_callback_verifies() {
    let form = CallbackForm::from_pairs([
        ("merchant_oid", OID),
        ("status", "success"),
        ("total_amount", "3456"),
        ("hash", "8hpACdmzlXwwKOyIeb26WplW3wglkksPH70eEiAL768="),
    ])
    .unwrap();

    assert!(form.verify(&signer()).is_ok());
    assert!(matches!(
        form.verify(&Signer::new(MERCHANT_ID, KEY, "other-salt")),
        Err(Error::InvalidHash)
    ));
}

#[test]
fn the_signer_debug_output_hides_the_key_and_salt() {
    let debug = format!("{:?}", signer());

    assert!(debug.contains(MERCHANT_ID));
    assert!(!debug.contains(KEY));
    assert!(!debug.contains(SALT));
}
