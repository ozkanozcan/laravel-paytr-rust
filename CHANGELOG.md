# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project follows
[Semantic Versioning](https://semver.org/) (0.x releases may change the API between minor versions).

## [0.3.2] - 2026-12-25

### Changed

- Accept Laravel Rust 0.5 as well as 0.3 to 0.4 (`laravel-rust = ">=0.3, <0.6"`). No code changes; the package builds
  and its tests pass on 0.5.

## [0.3.1] - 2026-12-18

### Changed

- The `laravel` feature now accepts Laravel Rust 0.4 as well as 0.3 (`laravel-rust = ">=0.3, <0.5"`). No
  code changes; the package builds and its tests pass on 0.4.

## [0.3.0] - 2026-12-09

### Changed

- Requires Laravel Rust 0.3 (`laravel-rust = "0.3"`), which replaced sqlx with its own database drivers. The
  integration uses the renamed `laravel::db` types (`Transaction`, `Connection`, `Row`). Applications on Laravel
  Rust 0.2 or older stay on the previous release of this package.

## [0.2.0] - 2026-12-05

### Changed

- **Breaking:** the `laravel` feature now requires Laravel Rust 0.2 (`laravel-rust = "0.2"`). Laravel Rust
  0.2 changed how embedded migrations are declared, so this release no longer builds against 0.1. Applications
  on Laravel Rust 0.1 stay on the previous release. The framework-independent core is unchanged.

## [0.1.0] - 2026-12-02

First release: PayTR iFrame API payments for Laravel Rust. Not affiliated with PayTR.

### Added

- `PaytrClient`: `get_token` (`/odeme/api/get-token`), `refund` (`/odeme/iade`, optional `reference_no` kept out of
  the token), `status` (`/odeme/durum-sorgu`, lenient parsing of amounts and refunds) and `verify_callback`.
- `Signer` with the four documented token formulas; the callback hash is compared in constant time over the raw
  values. Checked against vectors produced independently with PHP.
- Validated types: `Money` (minor units, no floats), `MerchantOid` (1-64 alphanumeric), `Basket` (PHP-compatible
  JSON, base64), `Currency`, `Lang`, `ReferenceNo`, and `PaymentRequest` checks for email, public IP, instalments and
  customer fields.
- Typed errors with PayTR's codes: `RefundErrorCode`, `StatusErrorCode`, `FailedReason`, `Error::TokenRejected`.
  The merchant key and salt never appear in errors, logs or `Debug` output.
- `IframeToken::html` / `html_with_nonce`: the escaped iframe markup with PayTR's resizer script.
- `laravel` feature (default): `PaytrConfig` section (`PAYTR_*` variables), `PaytrServiceProvider`, the
  `paytr_payments` table and `PaytrPayment` model, `handle_callback` and the `VerifyPaytrCallback` middleware,
  `PaymentSucceeded` / `PaymentFailed` events fired once per `merchant_oid`, and the `checkout_html`, `checkout_json`
  and `checkout_redirect` helpers. Backend features `sqlite` (default), `postgres` and `mysql`.
