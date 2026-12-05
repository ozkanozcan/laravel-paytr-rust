//! The PayTR client: get-token, refund, status query and callback verification.

use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Once};
use std::time::Duration;

use serde::{Deserialize, Deserializer};
use serde_json::Value;

use crate::callback::{Callback, CallbackForm};
use crate::error::{Error, RefundErrorCode, Result, StatusErrorCode};
use crate::iframe::IframeToken;
use crate::money::{Money, parse_lenient};
use crate::request::{PaymentRequest, RefundRequest};
use crate::settings::Settings;
use crate::signer::{Signer, TokenFields};
use crate::types::MerchantOid;

/// The get-token endpoint path.
pub const GET_TOKEN_PATH: &str = "/odeme/api/get-token";
/// The refund endpoint path.
pub const REFUND_PATH: &str = "/odeme/iade";
/// The status query endpoint path.
pub const STATUS_PATH: &str = "/odeme/durum-sorgu";

/// What a [`Transport`] got back.
#[derive(Debug, Clone)]
pub struct TransportResponse {
    /// The HTTP status code.
    pub status: u16,
    /// The raw response body.
    pub body: Vec<u8>,
}

/// The boxed future a [`Transport`] returns.
pub type TransportFuture<'a> = Pin<Box<dyn Future<Output = Result<TransportResponse>> + Send + 'a>>;

/// Sends a form to PayTR. The default transport uses `reqwest`; the `laravel` integration plugs in the framework's
/// HTTP client.
///
/// Implementations must not put the form into logs or errors.
pub trait Transport: Send + Sync + fmt::Debug + 'static {
    /// POST `form` as `application/x-www-form-urlencoded` to `url`.
    ///
    /// # Errors
    ///
    /// [`Error::Timeout`] when `timeout` passes, [`Error::Transport`] or [`Error::Http`] for other failures. An HTTP
    /// error status is not an error here; return it in the response.
    fn post_form<'a>(&'a self, url: &'a str, form: &'a [(&'a str, String)], timeout: Duration) -> TransportFuture<'a>;
}

#[derive(Debug, Clone)]
struct ReqwestTransport {
    http: reqwest::Client,
}

impl Transport for ReqwestTransport {
    fn post_form<'a>(&'a self, url: &'a str, form: &'a [(&'a str, String)], timeout: Duration) -> TransportFuture<'a> {
        Box::pin(async move {
            let response = self.http.post(url).timeout(timeout).form(form).send().await?;
            let status = response.status().as_u16();
            let body = response.bytes().await?.to_vec();

            Ok(TransportResponse { status, body })
        })
    }
}

/// A successful refund.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refund {
    /// The order id.
    pub merchant_oid: String,
    /// The refunded amount, parsed from PayTR's `return_amount` (`None` when absent or unreadable).
    pub return_amount: Option<Money>,
    /// Whether PayTR treated it as a test refund (`is_test=1`).
    pub is_test: bool,
    /// The `reference_no` you sent.
    pub reference_no: Option<String>,
}

/// One refund in a status answer. Every field is kept as PayTR sent it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct StatusRefund {
    /// `return_amount`, a decimal such as `1` or `10.25`.
    #[serde(default, deserialize_with = "lenient")]
    pub return_amount: Option<String>,
    /// `return_date`.
    #[serde(default, deserialize_with = "lenient")]
    pub return_date: Option<String>,
    /// `return_type`.
    #[serde(default, deserialize_with = "lenient")]
    pub return_type: Option<String>,
    /// `date_completed`.
    #[serde(default, deserialize_with = "lenient")]
    pub date_completed: Option<String>,
    /// `return_auth_code`.
    #[serde(default, deserialize_with = "lenient")]
    pub return_auth_code: Option<String>,
    /// `return_ref_num`.
    #[serde(default, deserialize_with = "lenient")]
    pub return_ref_num: Option<String>,
    /// `reference_no`, the reference sent with the refund.
    #[serde(default, deserialize_with = "lenient")]
    pub reference_no: Option<String>,
    /// `return_source`.
    #[serde(default, deserialize_with = "lenient")]
    pub return_source: Option<String>,
}

impl StatusRefund {
    /// The refunded amount, when PayTR's decimal could be read.
    #[must_use]
    pub fn amount(&self) -> Option<Money> {
        self.return_amount.as_deref().and_then(parse_lenient)
    }
}

/// A successful status query (`status: success`). Every field is kept as PayTR sent it; the amount helpers parse
/// the decimals (`10.80` or `10,8`) into [`Money`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[non_exhaustive]
pub struct StatusReport {
    /// `payment_amount`: the order amount, a decimal.
    #[serde(default, deserialize_with = "lenient")]
    pub payment_amount: Option<String>,
    /// `payment_total`: what the customer paid, a decimal.
    #[serde(default, deserialize_with = "lenient")]
    pub payment_total: Option<String>,
    /// `payment_date`.
    #[serde(default, deserialize_with = "lenient")]
    pub payment_date: Option<String>,
    /// `currency`.
    #[serde(default, deserialize_with = "lenient")]
    pub currency: Option<String>,
    /// `net_tutar`: the net amount after PayTR's commission.
    #[serde(default, deserialize_with = "lenient")]
    pub net_tutar: Option<String>,
    /// `kesinti_tutari`: PayTR's commission.
    #[serde(default, deserialize_with = "lenient")]
    pub kesinti_tutari: Option<String>,
    /// `taksit`: the instalment count.
    #[serde(default, deserialize_with = "lenient")]
    pub taksit: Option<String>,
    /// `kart_marka`: the card brand.
    #[serde(default, deserialize_with = "lenient")]
    pub kart_marka: Option<String>,
    /// `masked_pan`: the masked card number.
    #[serde(default, deserialize_with = "lenient")]
    pub masked_pan: Option<String>,
    /// `odeme_tipi`: `KART` or `EFT`.
    #[serde(default, deserialize_with = "lenient")]
    pub odeme_tipi: Option<String>,
    /// `test_mode`: `0` or `1`.
    #[serde(default, deserialize_with = "lenient")]
    pub test_mode: Option<String>,
    /// `returns`: the refunds of this payment.
    #[serde(default, deserialize_with = "refunds")]
    pub returns: Vec<StatusRefund>,
}

impl StatusReport {
    /// The order amount.
    #[must_use]
    pub fn payment_amount(&self) -> Option<Money> {
        self.payment_amount.as_deref().and_then(parse_lenient)
    }

    /// What the customer paid (can exceed the order amount with instalments).
    #[must_use]
    pub fn payment_total(&self) -> Option<Money> {
        self.payment_total.as_deref().and_then(parse_lenient)
    }

    /// The sum of the readable refund amounts.
    #[must_use]
    pub fn refunded(&self) -> Option<Money> {
        self.returns
            .iter()
            .try_fold(Money::ZERO, |sum, refund| sum.checked_add(refund.amount()?))
    }
}

#[derive(Deserialize)]
struct Envelope {
    #[serde(default, deserialize_with = "lenient")]
    status: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    token: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    reason: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    err_no: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    err_msg: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    merchant_oid: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    return_amount: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    is_test: Option<String>,
    #[serde(default, deserialize_with = "lenient")]
    reference_no: Option<String>,
}

/// A string, a number or a boolean as a string; anything else as `None`.
fn lenient<'de, D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Option<String>, D::Error> {
    Ok(match Value::deserialize(deserializer)? {
        Value::String(value) => Some(value),
        Value::Number(value) => Some(value.to_string()),
        Value::Bool(value) => Some(if value { "1" } else { "0" }.to_owned()),
        _ => None,
    })
}

fn refunds<'de, D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Vec<StatusRefund>, D::Error> {
    Ok(match Value::deserialize(deserializer)? {
        Value::Array(items) => items
            .into_iter()
            .filter_map(|item| serde_json::from_value(item).ok())
            .collect(),
        Value::Object(items) => items
            .into_iter()
            .filter_map(|(_, item)| serde_json::from_value(item).ok())
            .collect(),
        _ => Vec::new(),
    })
}

/// The PayTR client for one store.
///
/// Cheap to clone; clones share one connection pool. The merchant key and salt are never logged, never part of an
/// error and redacted in `Debug` output.
#[derive(Clone, Debug)]
pub struct PaytrClient {
    settings: Settings,
    signer: Signer,
    transport: Arc<dyn Transport>,
}

impl PaytrClient {
    /// A client that sends with `reqwest`.
    ///
    /// # Errors
    ///
    /// [`Error::Config`] for invalid settings or when the HTTP client cannot be built.
    pub fn new(settings: Settings) -> Result<Self> {
        install_tls_provider();

        let http = reqwest::Client::builder()
            .timeout(settings.http_timeout)
            .build()
            .map_err(|error| Error::Config(error.without_url().to_string()))?;

        Self::with_transport(settings, ReqwestTransport { http })
    }

    /// A client that sends through this transport.
    ///
    /// # Errors
    ///
    /// [`Error::Config`] for invalid settings.
    pub fn with_transport(settings: Settings, transport: impl Transport) -> Result<Self> {
        settings.validate()?;

        let signer = Signer::new(
            settings.merchant_id.clone(),
            settings.merchant_key.clone(),
            settings.merchant_salt.clone(),
        );

        Ok(Self {
            settings,
            signer,
            transport: Arc::new(transport),
        })
    }

    /// The settings.
    #[must_use]
    pub const fn settings(&self) -> &Settings {
        &self.settings
    }

    /// The signer for this store.
    #[must_use]
    pub const fn signer(&self) -> &Signer {
        &self.signer
    }

    fn ensure_configured(&self) -> Result<()> {
        if self.settings.is_configured() {
            Ok(())
        } else {
            Err(Error::NotConfigured)
        }
    }

    /// The form get-token would send for this request, `paytr_token` included. Useful to inspect or log a request
    /// (it holds no secret).
    ///
    /// # Errors
    ///
    /// [`Error::NotConfigured`], or [`Error::Validation`] for the request or a missing ok/fail URL.
    pub fn token_form(&self, request: &PaymentRequest) -> Result<Vec<(&'static str, String)>> {
        self.ensure_configured()?;
        request.validate()?;

        let ok_url = request
            .ok_url
            .clone()
            .or_else(|| self.settings.ok_url.clone())
            .ok_or_else(|| Error::validation("merchant_ok_url", "is required: set PAYTR_OK_URL or pass ok_url"))?;
        let fail_url = request
            .fail_url
            .clone()
            .or_else(|| self.settings.fail_url.clone())
            .ok_or_else(|| {
                Error::validation("merchant_fail_url", "is required: set PAYTR_FAIL_URL or pass fail_url")
            })?;

        let user_ip = request.user_ip.to_string();
        let payment_amount = request.payment_amount.to_minor_string();
        let user_basket = request.basket.encode();
        let no_installment = u8::from(request.no_installment).to_string();
        let max_installment = request.max_installment.to_string();
        let currency = request.currency.as_str();
        let test_mode = u8::from(self.settings.test_mode).to_string();

        let paytr_token = self.signer.get_token(&TokenFields {
            user_ip: &user_ip,
            merchant_oid: request.merchant_oid.as_str(),
            email: &request.email,
            payment_amount: &payment_amount,
            user_basket: &user_basket,
            no_installment: &no_installment,
            max_installment: &max_installment,
            currency,
            test_mode: &test_mode,
        });

        Ok(vec![
            ("merchant_id", self.settings.merchant_id.clone()),
            ("user_ip", user_ip),
            ("merchant_oid", request.merchant_oid.as_str().to_owned()),
            ("email", request.email.clone()),
            ("payment_amount", payment_amount),
            ("paytr_token", paytr_token),
            ("user_basket", user_basket),
            ("debug_on", u8::from(self.settings.debug).to_string()),
            ("no_installment", no_installment),
            ("max_installment", max_installment),
            ("user_name", request.user_name.clone()),
            ("user_address", request.user_address.clone()),
            ("user_phone", request.user_phone.clone()),
            ("merchant_ok_url", ok_url),
            ("merchant_fail_url", fail_url),
            (
                "timeout_limit",
                request.timeout_limit.unwrap_or(self.settings.timeout_limit).to_string(),
            ),
            ("currency", currency.to_owned()),
            ("test_mode", test_mode),
            ("lang", request.lang.unwrap_or(self.settings.lang).as_str().to_owned()),
        ])
    }

    /// Ask PayTR for an iframe token (`POST /odeme/api/get-token`).
    ///
    /// # Errors
    ///
    /// [`Error::NotConfigured`] and [`Error::Validation`] before anything is sent, [`Error::TokenRejected`] with
    /// PayTR's reason, and the transport errors.
    pub async fn get_token(&self, request: &PaymentRequest) -> Result<IframeToken> {
        let form = self.token_form(request)?;
        let envelope = self.post(GET_TOKEN_PATH, &form).await?;

        match envelope.status.as_deref() {
            Some("success") => {
                let token = envelope
                    .token
                    .ok_or_else(|| Error::InvalidResponse("success without a token".to_owned()))?;

                IframeToken::new(token)
            }
            Some("failed" | "error") => Err(Error::TokenRejected {
                reason: envelope
                    .reason
                    .or(envelope.err_msg)
                    .unwrap_or_else(|| "no reason given".to_owned()),
            }),
            _ => Err(Error::InvalidResponse(
                "get-token answered without a known status".to_owned(),
            )),
        }
    }

    /// Refund part or all of a payment (`POST /odeme/iade`).
    ///
    /// A refund moves money: on [`Error::is_outcome_unknown`] (a timeout, say), call [`status`](Self::status) before
    /// sending it again.
    ///
    /// # Errors
    ///
    /// [`Error::NotConfigured`] and [`Error::Validation`] before anything is sent, [`Error::Refund`] with PayTR's
    /// `err_no`, and the transport errors.
    pub async fn refund(&self, request: &RefundRequest) -> Result<Refund> {
        self.ensure_configured()?;
        request.validate()?;

        let merchant_oid = request.merchant_oid.as_str();
        let return_amount = request.amount.to_decimal_string();
        let paytr_token = self.signer.refund(merchant_oid, &return_amount);

        let mut form = vec![
            ("merchant_id", self.settings.merchant_id.clone()),
            ("merchant_oid", merchant_oid.to_owned()),
            ("return_amount", return_amount),
            ("paytr_token", paytr_token),
        ];
        if let Some(reference_no) = &request.reference_no {
            form.push(("reference_no", reference_no.as_str().to_owned()));
        }

        let envelope = self.post(REFUND_PATH, &form).await?;

        match envelope.status.as_deref() {
            Some("success") => Ok(Refund {
                merchant_oid: envelope.merchant_oid.unwrap_or_else(|| merchant_oid.to_owned()),
                return_amount: envelope.return_amount.as_deref().and_then(parse_lenient),
                is_test: envelope.is_test.as_deref() == Some("1"),
                reference_no: envelope.reference_no,
            }),
            Some("failed" | "error") => Err(Error::Refund {
                code: RefundErrorCode::from_code(envelope.err_no.as_deref().unwrap_or_default()),
                message: envelope
                    .err_msg
                    .or(envelope.reason)
                    .unwrap_or_else(|| "no message given".to_owned()),
            }),
            _ => Err(Error::InvalidResponse(
                "the refund service answered without a known status".to_owned(),
            )),
        }
    }

    /// Query a payment (`POST /odeme/durum-sorgu`).
    ///
    /// # Errors
    ///
    /// [`Error::NotConfigured`], [`Error::Status`] with PayTR's `err_no` (`004` for an unknown or unpaid order), and
    /// the transport errors.
    pub async fn status(&self, merchant_oid: &MerchantOid) -> Result<StatusReport> {
        self.ensure_configured()?;

        let form = vec![
            ("merchant_id", self.settings.merchant_id.clone()),
            ("merchant_oid", merchant_oid.as_str().to_owned()),
            ("paytr_token", self.signer.status(merchant_oid.as_str())),
        ];

        let body = self.post_raw(STATUS_PATH, &form).await?;
        let envelope: Envelope = parse_json(&body)?;

        match envelope.status.as_deref() {
            Some("success") => parse_json(&body),
            Some("failed" | "error") => Err(Error::Status {
                code: StatusErrorCode::from_code(envelope.err_no.as_deref().unwrap_or_default()),
                message: envelope
                    .err_msg
                    .or(envelope.reason)
                    .unwrap_or_else(|| "no message given".to_owned()),
            }),
            _ => Err(Error::InvalidResponse(
                "the status service answered without a known status".to_owned(),
            )),
        }
    }

    /// Verify a callback and parse it. Answer PayTR with [`CALLBACK_RESPONSE`](crate::CALLBACK_RESPONSE) (`OK`)
    /// once the result is stored, also for repeated notifications.
    ///
    /// # Errors
    ///
    /// [`Error::NotConfigured`], [`Error::InvalidHash`] and [`Error::InvalidCallback`].
    pub fn verify_callback(&self, form: &CallbackForm) -> Result<Callback> {
        self.ensure_configured()?;

        form.verify(&self.signer)
    }

    async fn post(&self, path: &str, form: &[(&str, String)]) -> Result<Envelope> {
        let body = self.post_raw(path, form).await?;

        parse_json(&body)
    }

    async fn post_raw(&self, path: &str, form: &[(&str, String)]) -> Result<Vec<u8>> {
        let url = self.settings.endpoint(path);
        let TransportResponse { status, body } =
            self.transport.post_form(&url, form, self.settings.http_timeout).await?;

        if !(200..300).contains(&status) {
            tracing::warn!(status, path, "paytr: unexpected HTTP status");

            return Err(Error::InvalidResponse(format!("HTTP {status} from {path}")));
        }

        Ok(body)
    }
}

fn parse_json<T: for<'de> Deserialize<'de>>(body: &[u8]) -> Result<T> {
    serde_json::from_slice(body).map_err(|_| Error::InvalidResponse("the body is not the expected JSON".to_owned()))
}

fn install_tls_provider() {
    static INSTALL: Once = Once::new();

    // reqwest is built without a crypto provider and panics building any client without one.
    INSTALL.call_once(|| {
        if rustls::crypto::CryptoProvider::get_default().is_none() {
            // rustls deprecates the ring provider (no post-quantum key exchange), but the
            // alternative compiles aws-lc's C sources, which laravel-rust avoids too.
            #[allow(deprecated)]
            let _ = rustls::crypto::ring::default_provider().install_default();
        }
    });
}
