use std::fmt;

use ::laravel::config::Section;
use ::laravel::time::ExactDuration;

use crate::error::Result;
use crate::settings::Settings;
use crate::types::{Lang, Secret};

/// The `paytr` configuration section, read from the environment.
///
/// Take the merchant id, key and salt from the PayTR merchant panel (Destek & Kurulum > Entegrasyon Bilgileri) and
/// keep them in `.env`, never in code. `Debug` redacts the key and the salt.
///
/// Change single fields in `src/app.rs` with `config.section_mut::<PaytrConfig>().debug = true`.
#[derive(Clone, Section)]
pub struct PaytrConfig {
    /// The store number (`merchant_id`).
    #[env("PAYTR_MERCHANT_ID")]
    pub merchant_id: String,
    /// The merchant key, the HMAC key of every token.
    #[env("PAYTR_MERCHANT_KEY")]
    pub merchant_key: String,
    /// The merchant salt.
    #[env("PAYTR_MERCHANT_SALT")]
    pub merchant_salt: String,
    /// Send `test_mode=1`: test payments on a store that is already live.
    #[env("PAYTR_TEST_MODE", default = false)]
    pub test_mode: bool,
    /// The default `merchant_ok_url` (where the customer lands after paying; it confirms nothing).
    #[env("PAYTR_OK_URL")]
    pub ok_url: Option<String>,
    /// The default `merchant_fail_url`.
    #[env("PAYTR_FAIL_URL")]
    pub fail_url: Option<String>,
    /// Minutes the customer has to pay (`timeout_limit`).
    #[env("PAYTR_TIMEOUT_LIMIT", default = 30)]
    pub timeout_limit: u32,
    /// Send `debug_on=1` so get-token names invalid fields. Turn it on while integrating.
    #[env("PAYTR_DEBUG", default = false)]
    pub debug: bool,
    /// The payment page language: `tr` or `en`.
    #[env("PAYTR_LANG", default = "tr")]
    pub lang: String,
    /// The PayTR host. Only change it for tests (`http://127.0.0.1:...`) or a forward proxy.
    #[env("PAYTR_BASE_URL", default = "https://www.paytr.com")]
    pub base_url: String,
    /// The HTTP timeout of each PayTR request.
    #[env("PAYTR_HTTP_TIMEOUT", seconds, default = 60)]
    pub http_timeout: ExactDuration,
}

impl fmt::Debug for PaytrConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PaytrConfig")
            .field("merchant_id", &self.merchant_id)
            .field("merchant_key", &Secret::new(self.merchant_key.as_str()))
            .field("merchant_salt", &Secret::new(self.merchant_salt.as_str()))
            .field("test_mode", &self.test_mode)
            .field("ok_url", &self.ok_url)
            .field("fail_url", &self.fail_url)
            .field("timeout_limit", &self.timeout_limit)
            .field("debug", &self.debug)
            .field("lang", &self.lang)
            .field("base_url", &self.base_url)
            .finish_non_exhaustive()
    }
}

impl PaytrConfig {
    /// The framework-independent client settings for this section.
    ///
    /// # Errors
    ///
    /// [`Error::Validation`](crate::Error::Validation) for an unknown `PAYTR_LANG`.
    pub fn settings(&self) -> Result<Settings> {
        let non_empty = |value: &Option<String>| value.clone().filter(|value| !value.trim().is_empty());

        Ok(Settings {
            merchant_id: self.merchant_id.trim().to_owned(),
            merchant_key: Secret::new(self.merchant_key.trim()),
            merchant_salt: Secret::new(self.merchant_salt.trim()),
            test_mode: self.test_mode,
            ok_url: non_empty(&self.ok_url),
            fail_url: non_empty(&self.fail_url),
            timeout_limit: self.timeout_limit,
            debug: self.debug,
            lang: self.lang.parse::<Lang>()?,
            base_url: self.base_url.clone(),
            http_timeout: self.http_timeout.into(),
        })
    }
}
