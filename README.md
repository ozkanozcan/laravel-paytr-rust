# laravel-paytr

> Part of **OzSuite**, open-source packages for Laravel Rust by Özkan Özcan. A community package, not an official Laravel package. See [all OzSuite packages](https://github.com/ozkanozcan/laravel-rust-packages).

PayTR iFrame API payments for [Laravel Rust](https://laravel.com/rust): signed get-token requests, hash-verified and
idempotent callbacks with `PaymentSucceeded` / `PaymentFailed` events, refunds and status queries. It is the Rust
counterpart of community PHP packages such as [`gizemsever/laravel-paytr`](https://github.com/GizemSever/laravel-paytr)
and [`furkanmeclis/laravel-paytr`](https://packagist.org/packages/furkanmeclis/laravel-paytr) (iFrame part).

**Not affiliated with PayTR.** PayTR is a trademark of its owner. This crate is built from PayTR's public developer
documentation at [dev.paytr.com](https://dev.paytr.com).

> **Beta notice.** Laravel Rust (`laravel-rust` 0.3.x to 0.5.x) is pre-1.0 and its API may change. All framework code lives in
> the `integration` module behind the `laravel` feature, so a framework change only touches that layer. The PayTR
> client, signer and callback verifier do not depend on the framework.

## Installation

```shell
cargo add laravel-paytr
```

Without the framework (client, signer and callback verifier only):

```shell
cargo add laravel-paytr --no-default-features
```

## Register the provider

Laravel Rust has no package auto-discovery. Add the provider in `src/app.rs`:

```rust
use laravel::Application;
use laravel_paytr::PaytrServiceProvider;

Application::configure().with_providers(|providers| {
    providers.add(PaytrServiceProvider);
})
```

It registers the `paytr` config section, the `paytr_payments` migration and a `PaytrClient` singleton that sends through
the framework's HTTP client. Run the migration:

```shell
laravel migrate
```

## Configuration

Keep the credentials in `.env`, never in code. `Debug` output, logs and errors never show the key or the salt.

| Variable | Default | Meaning |
| --- | --- | --- |
| `PAYTR_MERCHANT_ID` | empty | Store number (`merchant_id`), digits only. |
| `PAYTR_MERCHANT_KEY` | empty | Merchant key, the HMAC key of every token. Secret. |
| `PAYTR_MERCHANT_SALT` | empty | Merchant salt. Secret. |
| `PAYTR_TEST_MODE` | `false` | Send `test_mode=1`: test payments on a store that is already live. |
| `PAYTR_OK_URL` | none | Default `merchant_ok_url` (where the customer lands after paying). |
| `PAYTR_FAIL_URL` | none | Default `merchant_fail_url`. |
| `PAYTR_TIMEOUT_LIMIT` | `30` | Minutes the customer has to pay (`timeout_limit`). |
| `PAYTR_DEBUG` | `false` | Send `debug_on=1` so get-token names invalid fields. Turn it on while integrating. |
| `PAYTR_LANG` | `tr` | Payment page language, `tr` or `en`. |
| `PAYTR_BASE_URL` | `https://www.paytr.com` | Only for tests or a forward proxy. Plain `http` is refused except on localhost. |
| `PAYTR_HTTP_TIMEOUT` | `60` | HTTP timeout in seconds. |

Missing credentials do not stop the application from booting, but every call fails with `Error::NotConfigured`. An
invalid value (non-numeric merchant id, unknown language, plain-http base URL) fails the boot.

### Getting test credentials

1. Open a PayTR store and log in to the **merchant panel** (Mağaza Paneli).
2. Go to **Destek & Kurulum > Entegrasyon Bilgileri**. The "API Entegrasyon Bilgileri" section lists the store number
   (`merchant_id`), the store password (`merchant_key`) and the secret key (`merchant_salt`). Put them in `.env`.
3. Enter your callback URL (for example `https://your-app.example/api/paytr/callback`) on the **Ayarlar** (Settings)
   page of the panel. It must be reachable from the internet; use a tunnel when developing locally.
4. A new store stays in test mode until you request live mode. Make a test payment: the PayTR test page comes with test
   card details filled in. The transaction then shows under **İşlem & Rapor > İşlemler**.
5. When a test payment shows as "Başarılı" (Successful), request live mode under **Destek & Kurulum > Canlı Mod**. On a
   live store, set `PAYTR_TEST_MODE=true` to run further test payments.

## Usage with Laravel

### 1. Start a payment and show the iframe

```rust
use laravel::container::Inject;
use laravel::http::Request;
use laravel_paytr::integration::checkout_html;
use laravel_paytr::{Basket, MerchantOid, Money, PaymentRequest, PaytrClient};

async fn checkout(client: Inject<PaytrClient>, request: Request) -> laravel::Result<laravel::view::Html> {
    let total = Money::parse("84.50")?; // 8450 kuruş, never a float
    let payment = PaymentRequest::new(
        MerchantOid::new("ORDER42")?,      // 1-64 ASCII letters and digits, unique per attempt
        "buyer@example.com",                // ASCII, at most 100 characters
        request.ip(),                       // the customer's PUBLIC IP, see below
        total,
        Basket::new().item("Sample product", total, 1),
    )
    .customer("Ada Yılmaz", "Atatürk Cd. 1, İstanbul", "05555555555")
    .max_installment(6)?;

    let token = client
        .get_token(&payment)
        .await
        .map_err(|error| laravel::Error::new(502, error))?;

    // Store ORDER42 with its total as "pending" in your own orders table here.

    Ok(checkout_html(&token))
}
```

`checkout_html` renders PayTR's resizer script, the iframe and the resizer call. For other front ends use
`checkout_json(&token)` (token, iframe URL, script URL, iframe id) or `checkout_redirect(&token)` (full-page payment).
In the core, `IframeToken::html_with_nonce(nonce)` adds a CSP nonce to both script tags.

### 2. Handle the callback

```rust
use laravel_paytr::handle_callback;

.with_routing(|routing, _| {
    // API routes are outside CSRF protection, as PayTR's server cannot send a CSRF token.
    routing.api(|route| {
        route.post("/paytr/callback", handle_callback);
    });
})
```

`handle_callback` verifies the hash in constant time, stores the result in `paytr_payments` (unique `merchant_oid`),
fires `PaymentSucceeded` or `PaymentFailed` once, and answers plain text `OK`. A repeated notification (PayTR retries
until it gets `OK`) is answered `OK` without firing anything. An invalid hash gets a `400`.

### 3. React to the events

```rust
use laravel::event::Event;
use laravel_paytr::{PaymentFailed, PaymentSucceeded};

.with_events(|events, _| {
    events.listen(async |event: Event<PaymentSucceeded>| -> laravel::Result<()> {
        let callback = &event.callback;
        // Load the order by callback.merchant_oid, check callback.total_amount >= its total and the
        // currency, then mark it paid. total_amount can exceed the order total (instalment interest).
        Ok(())
    });
    events.listen(async |event: Event<PaymentFailed>| {
        tracing::info!(reason = ?event.callback.failed_reason_code, "payment failed");
    });
})
```

The events are `#[event(at_dispatch)]`: listeners run inside the transaction that records the callback. If a listener
returns an error, the record rolls back, PayTR receives a `500` instead of `OK`, retries a minute later, and the event
fires again. Keep listeners short and idempotent on your side (marking an order paid twice must be harmless); dispatch
a queued job for emails and other slow work.

To handle callbacks yourself, put the `VerifyPaytrCallback` middleware on your route: it answers `400` to an invalid
hash and leaves the verified `Callback` in `request.extension::<Callback>()`. Your handler then owns idempotency, or
calls `laravel_paytr::integration::record_callback`.

### Refunds and status

```rust
use laravel_paytr::{MerchantOid, Money, ReferenceNo, RefundRequest};

let oid = MerchantOid::new("ORDER42")?;
let refund = client
    .refund(&RefundRequest::new(oid.clone(), Money::parse("11.97")?).reference_no(ReferenceNo::new("RET1")?))
    .await?;

let report = client.status(&oid).await?;
println!("{:?} paid, {:?} refunded", report.payment_total(), report.refunded());
```

Errors carry PayTR's codes: `Error::TokenRejected { reason }`, `Error::Refund { code: RefundErrorCode, .. }`,
`Error::Status { code: StatusErrorCode, .. }`, and `Callback::failed_reason_code: Option<FailedReason>`.

## Usage without the framework

```rust
use laravel_paytr::{CallbackForm, PaytrClient, Settings};

let mut settings = Settings::new(merchant_id, merchant_key, merchant_salt);
settings.ok_url = Some("https://shop.example/thanks".into());
settings.fail_url = Some("https://shop.example/cart".into());
let client = PaytrClient::new(settings)?;

let token = client.get_token(&payment).await?;
let html = token.html();

// In your callback endpoint, with the raw x-www-form-urlencoded body:
let callback = client.verify_callback(&CallbackForm::from_urlencoded(body)?)?;
// Store the result once per merchant_oid, then answer "OK".
```

`Signer` exposes the four documented token formulas on their own.

## Security notes

- **Only the callback confirms a payment.** The customer reaching `merchant_ok_url` proves nothing: the payment may not
  be approved yet, and anyone can open that URL. Fulfil orders only from `PaymentSucceeded` (or a verified callback).
- **Always verify the hash.** It is checked in constant time over the raw POST values, before anything is parsed.
  Only `merchant_oid`, `status` and `total_amount` are signed; the other callback fields are informative.
- **Compare the amount.** Check `total_amount` and the currency against the order you stored when creating the payment.
  `total_amount` may be higher than `payment_amount` (instalments); that is not an error.
- **Idempotency.** PayTR repeats a callback until it gets `OK`. The `paytr_payments` unique key makes the first callback
  per `merchant_oid` win, also for concurrent deliveries; later ones only get `OK`.
- **Public IP.** `user_ip` must be the customer's public IP. Behind a load balancer, configure trusted proxies so
  `request.ip()` is the client. On a local machine every request comes from `127.0.0.1`; the crate refuses loopback and
  private addresses, so send your own public IP while testing locally (for example from `curl ifconfig.me`).
- **Test mode.** `PAYTR_TEST_MODE=true` only matters for a live store; a store that is not live yet is in test mode
  anyway. Callbacks carry `test_mode`, which is stored and exposed as `Callback::test_mode`: do not ship goods for test
  payments on a live store.
- **Refunds move money.** On a timeout (`Error::is_outcome_unknown`), query the status before sending a refund again.
- **Secrets.** The merchant key and salt live in `.env`; they are redacted from `Debug` output and never part of an
  error or a log line.

## Amounts

`Money` holds minor units (kuruş) in a `u64` and has no float conversion. `Money::parse("34.56")` is `3456`.
`payment_amount` and `total_amount` are sent as integer strings (`"3456"`); basket prices and refund amounts as decimals
with a `.` separator (`"34.56"`). The basket is `base64(JSON [[name, unit price, quantity], ...])`, encoded like PHP's
`json_encode`, and the token is computed over that base64 string.

## Feature flags

| Feature | Default | Meaning |
| --- | --- | --- |
| `laravel` | yes | The Laravel Rust integration. Needs a database backend. |
| `sqlite` | yes | SQLite backend for `laravel-rust`. |
| `postgres` | no | PostgreSQL backend: `default-features = false, features = ["laravel", "postgres"]`. |
| `mysql` | no | MySQL backend. |

## Not in this version

Deferred on purpose: the Direct API (card data on your servers, which brings PCI DSS scope), card storage
(tokenisation), the Link API, instalment rate queries, BIN lookup, the transaction list, and marketplace (platform)
transfers.

## Testing

`cargo test` runs without network access or PayTR credentials: the signer is checked against vectors produced
independently with PHP 8.4 (`base64_encode(hash_hmac('sha256', ...))`), HTTP calls go to `wiremock`, and the callback
flow runs against the framework's in-memory SQLite.

An end-to-end test needs your own PayTR test-store credentials in `.env` (never in code) and a callback URL reachable
from the internet. In application tests, `laravel::event::fake()` records `PaymentSucceeded` / `PaymentFailed`, and
`laravel::http::client::fake()` can answer the PayTR endpoints.

Official documentation used: [iFrame API step 1](https://dev.paytr.com/iframe-api/iframe-api-1-adim),
[step 2 (callback)](https://dev.paytr.com/iframe-api/iframe-api-2-adim), [refund API](https://dev.paytr.com/iade-api),
[status query](https://dev.paytr.com/durum-sorgu) and [error codes](https://dev.paytr.com/hata-kodlari).

## Türkçe

PayTR iFrame API entegrasyonu: imzalı get-token isteği, hash doğrulamalı ve tekrar eden bildirimlere dayanıklı
callback (her `merchant_oid` için `PaymentSucceeded` / `PaymentFailed` olayı yalnızca bir kez), iade ve durum sorgu.
PayTR ile bir bağlantısı yoktur.

- Bilgileri Mağaza Paneli > Destek & Kurulum > Entegrasyon Bilgileri sayfasından alıp `.env` dosyasına yazın
  (`PAYTR_MERCHANT_ID`, `PAYTR_MERCHANT_KEY`, `PAYTR_MERCHANT_SALT`), koda yazmayın.
- Bildirim URL'si olarak `handle_callback` rotasını (örneğin `/api/paytr/callback`) panelde tanımlayın. Siparişi
  yalnızca bildirim onaylar; `merchant_ok_url` sayfası ödemenin onaylandığını göstermez.
- Tutarlar kuruş cinsindendir (`Money::parse("34.56")` = 3456); ondalıklı sayı (float) kullanılmaz.
- `user_ip` müşterinin dış (public) IP adresi olmalıdır. Yerel makinede test ederken kendi dış IP adresinizi gönderin.
- Testler PayTR'a bağlanmaz. Uçtan uca test için kendi test mağazası bilgilerinizi `.env` dosyasına yazmanız gerekir.

## OzSuite packages

OzSuite is a family of open-source packages for Laravel Rust, maintained by Özkan Özcan. The full, up-to-date list lives at [ozkanozcan/laravel-rust-packages](https://github.com/ozkanozcan/laravel-rust-packages).

## Support and custom work

This package is built and maintained by [Özkan Özcan](https://ozkanozcan.com). See it running in the
[live demo](https://rustdemo.ozkanozcan.com).

Need a fix sooner, a custom feature, a port of another Laravel package, or a project moved to Laravel Rust?
[Hire me](https://ozkanozcan.com/laravel-rust/?utm_source=github&utm_medium=readme&utm_campaign=laravel-paytr-rust): I reply within one working day.

## License

MIT. See [LICENSE](LICENSE).
