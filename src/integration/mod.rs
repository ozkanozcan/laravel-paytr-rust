//! The Laravel Rust integration, behind the `laravel` feature.
//!
//! Everything that touches the framework's API lives in this module so beta changes stay local. The core
//! ([`crate::PaytrClient`], [`crate::Signer`], [`crate::CallbackForm`]) never depends on it.

mod callback;
mod checkout;
mod config;
mod events;
mod models;
mod provider;
mod transport;

pub use callback::{CallbackOutcome, VerifyPaytrCallback, handle_callback, record_callback, verify_request};
pub use checkout::{CheckoutPayload, checkout_html, checkout_json, checkout_redirect};
pub use config::PaytrConfig;
pub use events::{PaymentFailed, PaymentSucceeded};
pub use models::PaytrPayment;
pub use provider::PaytrServiceProvider;
pub use transport::LaravelTransport;
