//! [PayTR](https://www.paytr.com) iFrame API payments for [Laravel Rust](https://laravel.com/rust).
//!
//! Not affiliated with PayTR. A community package, not an official Laravel package.
//!
//! The crate has two layers:
//!
//! - The **core** ([`PaytrClient`], [`Signer`], [`CallbackForm`], [`Money`], [`Basket`], [`IframeToken`]) does not
//!   depend on any framework and compiles with `--no-default-features`. It signs get-token, refund and status
//!   requests, verifies callbacks in constant time and renders the iframe.
//! - The **`laravel` feature** (on by default) adds the integration in [`integration`]: the `paytr` config section,
//!   the [`PaytrServiceProvider`], the `paytr_payments` table, the callback handler and middleware that answer `OK`
//!   and fire [`PaymentSucceeded`] / [`PaymentFailed`] exactly once per `merchant_oid`, and checkout helpers.
//!
//! Only the callback confirms a payment. The page PayTR sends the customer to (`merchant_ok_url`) proves nothing.
//!
//! ```
//! use laravel_paytr::{Signer, CallbackForm};
//!
//! let signer = Signer::new("123456", "merchant-key", "merchant-salt");
//! let hash = signer.callback_hash("ORDER42", "success", "3456");
//! let form = CallbackForm::from_pairs([
//!     ("merchant_oid", "ORDER42"),
//!     ("status", "success"),
//!     ("total_amount", "3456"),
//!     ("hash", hash.as_str()),
//! ])?;
//!
//! let callback = form.verify(&signer)?;
//! assert!(callback.is_success());
//! assert_eq!(callback.total_amount.to_decimal_string(), "34.56");
//! # Ok::<(), laravel_paytr::Error>(())
//! ```

mod basket;
mod callback;
mod client;
mod error;
pub mod iframe;
mod money;
mod request;
mod settings;
mod signer;
mod types;

#[cfg(feature = "laravel")]
pub mod integration;

pub use basket::{Basket, BasketItem};
pub use callback::{CALLBACK_RESPONSE, Callback, CallbackForm};
pub use client::{
    GET_TOKEN_PATH, PaytrClient, REFUND_PATH, Refund, STATUS_PATH, StatusRefund, StatusReport, Transport,
    TransportFuture, TransportResponse,
};
pub use error::{Error, FailedReason, RefundErrorCode, Result, StatusErrorCode};
pub use iframe::IframeToken;
pub use money::Money;
pub use request::{PaymentRequest, RefundRequest};
pub use settings::{DEFAULT_BASE_URL, Settings};
pub use signer::{Signer, TokenFields};
pub use types::{Currency, Lang, MAX_MERCHANT_OID_LEN, MerchantOid, PaymentStatus, PaymentType, ReferenceNo, Secret};

#[cfg(feature = "laravel")]
pub use integration::{
    LaravelTransport, PaymentFailed, PaymentSucceeded, PaytrConfig, PaytrPayment, PaytrServiceProvider,
    VerifyPaytrCallback, handle_callback,
};
