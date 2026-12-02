use std::time::Duration;

use ::laravel::http::client::{self, Error as HttpError};
use ::laravel::time::ExactDuration;

use crate::client::{Transport, TransportFuture, TransportResponse};
use crate::error::Error;

/// Sends PayTR requests through the framework's HTTP client (`laravel::http::client`).
///
/// The service provider installs it, so an application test can answer PayTR with
/// `laravel::http::client::fake()` instead of running a server. The
/// form (it holds the `paytr_token`) never appears in errors.
#[derive(Debug, Clone, Copy, Default)]
pub struct LaravelTransport;

impl Transport for LaravelTransport {
    fn post_form<'a>(&'a self, url: &'a str, form: &'a [(&'a str, String)], timeout: Duration) -> TransportFuture<'a> {
        Box::pin(async move {
            let response = client::post(url)
                .accept_json()
                .form(form)
                .timeout(ExactDuration::from(timeout))
                .send()
                .await
                .map_err(|error| match error {
                    HttpError::Connection(connection) if connection.is_timeout() => Error::Timeout,
                    // The framework's errors carry the URL without its query and never the body.
                    other => Error::Transport(other.to_string()),
                })?;

            Ok(TransportResponse {
                status: response.status().as_u16(),
                body: response.bytes().to_vec(),
            })
        })
    }
}
