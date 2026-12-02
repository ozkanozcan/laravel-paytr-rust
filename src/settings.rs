//! Framework-independent client settings.

use std::fmt;
use std::time::Duration;

use crate::error::{Error, Result};
use crate::request::validate_url;
use crate::types::{Lang, Secret};

/// PayTR's production host. The iFrame, refund and status services all live here.
pub const DEFAULT_BASE_URL: &str = "https://www.paytr.com";

/// Store credentials and defaults for every request.
///
/// `Debug` redacts the merchant key and salt.
#[derive(Clone)]
pub struct Settings {
    /// The store number (`merchant_id`), digits only.
    pub merchant_id: String,
    /// The merchant key (`merchant_key`): the HMAC key.
    pub merchant_key: Secret,
    /// The merchant salt (`merchant_salt`).
    pub merchant_salt: Secret,
    /// Send `test_mode=1`: a test payment on a store that is already live.
    pub test_mode: bool,
    /// The default `merchant_ok_url`.
    pub ok_url: Option<String>,
    /// The default `merchant_fail_url`.
    pub fail_url: Option<String>,
    /// Minutes the customer has to pay (`timeout_limit`, PayTR's default is 30). `0` means no limit.
    pub timeout_limit: u32,
    /// Send `debug_on=1`, so get-token explains invalid fields. Turn it on while integrating.
    pub debug: bool,
    /// The payment page language.
    pub lang: Lang,
    /// The PayTR host, `https://www.paytr.com`. Plain `http` is accepted only for `localhost` and `127.0.0.1` (tests).
    pub base_url: String,
    /// The HTTP timeout of each request.
    pub http_timeout: Duration,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            merchant_id: String::new(),
            merchant_key: Secret::default(),
            merchant_salt: Secret::default(),
            test_mode: false,
            ok_url: None,
            fail_url: None,
            timeout_limit: 30,
            debug: false,
            lang: Lang::Tr,
            base_url: DEFAULT_BASE_URL.to_owned(),
            http_timeout: Duration::from_secs(60),
        }
    }
}

impl fmt::Debug for Settings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Settings")
            .field("merchant_id", &self.merchant_id)
            .field("merchant_key", &self.merchant_key)
            .field("merchant_salt", &self.merchant_salt)
            .field("test_mode", &self.test_mode)
            .field("ok_url", &self.ok_url)
            .field("fail_url", &self.fail_url)
            .field("timeout_limit", &self.timeout_limit)
            .field("debug", &self.debug)
            .field("lang", &self.lang)
            .field("base_url", &self.base_url)
            .field("http_timeout", &self.http_timeout)
            .finish()
    }
}

impl Settings {
    /// Settings for one store, with the defaults for everything else.
    #[must_use]
    pub fn new(
        merchant_id: impl Into<String>,
        merchant_key: impl Into<Secret>,
        merchant_salt: impl Into<Secret>,
    ) -> Self {
        Self {
            merchant_id: merchant_id.into(),
            merchant_key: merchant_key.into(),
            merchant_salt: merchant_salt.into(),
            ..Self::default()
        }
    }

    /// Whether the merchant id, key and salt are all set.
    #[must_use]
    pub fn is_configured(&self) -> bool {
        !self.merchant_id.is_empty() && !self.merchant_key.is_empty() && !self.merchant_salt.is_empty()
    }

    /// Check the settings. Empty credentials are not an error here (see [`Error::NotConfigured`]).
    ///
    /// # Errors
    ///
    /// [`Error::Config`] for a merchant id with non-digits, a base URL that is not `https` (except on localhost), or
    /// a malformed ok/fail URL.
    pub fn validate(&self) -> Result<()> {
        if !self.merchant_id.is_empty() && !self.merchant_id.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(Error::Config("PAYTR_MERCHANT_ID must contain only digits".to_owned()));
        }

        let base = self.base_url.trim_end_matches('/');
        let local = ["http://127.0.0.1", "http://localhost", "http://[::1]"]
            .iter()
            .any(|prefix| base == *prefix || base.starts_with(&format!("{prefix}:")));

        if !(base.starts_with("https://") || local) {
            return Err(Error::Config(
                "the PayTR base URL must use https (plain http only for localhost)".to_owned(),
            ));
        }

        for (name, url) in [("PAYTR_OK_URL", &self.ok_url), ("PAYTR_FAIL_URL", &self.fail_url)] {
            if let Some(url) = url {
                validate_url("merchant_ok_url", url).map_err(|_| {
                    Error::Config(format!(
                        "{name} must be an absolute http(s) URL of at most 400 characters"
                    ))
                })?;
            }
        }

        Ok(())
    }

    pub(crate) fn endpoint(&self, path: &str) -> String {
        format!("{}{path}", self.base_url.trim_end_matches('/'))
    }
}
