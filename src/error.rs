//! Typed errors, including the error codes PayTR returns.

use std::fmt;

/// Result type used across the crate.
pub type Result<T, E = Error> = std::result::Result<T, E>;

macro_rules! codes {
    (
        $(#[$meta:meta])*
        $name:ident {
            $( $(#[$variant_meta:meta])* $variant:ident = $code:literal, )*
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash)]
        pub enum $name {
            $( $(#[$variant_meta])* $variant, )*
            /// A code this crate does not know, as PayTR sent it.
            Other(String),
        }

        impl $name {
            /// Parse the code as PayTR sends it.
            #[must_use]
            pub fn from_code(code: &str) -> Self {
                match code.trim() {
                    $( $code => Self::$variant, )*
                    other => Self::Other(other.to_owned()),
                }
            }

            /// The code as PayTR spells it.
            #[must_use]
            pub fn as_str(&self) -> &str {
                match self {
                    $( Self::$variant => $code, )*
                    Self::Other(code) => code,
                }
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.as_str())
            }
        }
    };
}

codes! {
    /// The `err_no` of a failed refund (`/odeme/iade`), from <https://dev.paytr.com/hata-kodlari>.
    RefundErrorCode {
        /// `000`: refunds are locked while the payout runs, retry later.
        Locked = "000",
        /// `001`: invalid request, or the store is not active.
        InvalidRequest = "001",
        /// `002`: invalid `merchant_oid`.
        InvalidMerchantOid = "002",
        /// `003`: invalid `return_amount`.
        InvalidAmount = "003",
        /// `004`: `paytr_token` missing or wrong (check the merchant key and salt).
        InvalidToken = "004",
        /// `005`: no successful payment with this `merchant_oid`.
        PaymentNotFound = "005",
        /// `006`: the total refund would exceed the payment amount (the example on <https://dev.paytr.com/iade-api>).
        TotalExceedsPayment = "006",
        /// `007`: the payment exists but its callback was not acknowledged yet.
        NotNotified = "007",
        /// `008`: this payment type cannot be refunded.
        NotRefundable = "008",
        /// `009`: the total refund would exceed the payment amount.
        ExceedsPayment = "009",
        /// `010`: the net balance is not enough for the refund.
        InsufficientBalance = "010",
        /// `011`: payments older than a year cannot be refunded.
        TooOld = "011",
    }
}

codes! {
    /// The `err_no` of a failed status query (`/odeme/durum-sorgu`), from <https://dev.paytr.com/hata-kodlari>.
    StatusErrorCode {
        /// `001`: invalid request, or the store is not active.
        InvalidRequest = "001",
        /// `002`: invalid `merchant_oid`.
        InvalidMerchantOid = "002",
        /// `003`: `paytr_token` missing or wrong (check the merchant key and salt).
        InvalidToken = "003",
        /// `004`: no (successful) payment with this `merchant_oid`.
        NotFound = "004",
    }
}

codes! {
    /// The `failed_reason_code` of a failed payment callback, from the iFrame API step 2 documentation.
    FailedReason {
        /// `0`: various, read `failed_reason_msg` (for example an insufficient card limit).
        Various = "0",
        /// `1`: the customer did not complete authentication (no mobile number entered).
        AuthenticationNotPerformed = "1",
        /// `2`: authentication failed (wrong SMS password).
        AuthenticationFailed = "2",
        /// `3`: not approved after the security checks.
        SecurityCheck = "3",
        /// `6`: the customer left the payment page or `timeout_limit` passed.
        CustomerAbandoned = "6",
        /// `8`: this card cannot pay in instalments.
        InstallmentNotAllowed = "8",
        /// `9`: the store is not authorised for this card.
        CardNotAuthorized = "9",
        /// `10`: the transaction requires 3D Secure.
        ThreeDSecureRequired = "10",
        /// `11`: fraud alert, review the customer.
        FraudAlert = "11",
        /// `99`: technical integration error (sent when `debug_on` is 0).
        IntegrationError = "99",
    }
}

/// Everything that can go wrong talking to PayTR or checking its callback.
///
/// No variant ever contains the merchant key or the merchant salt.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A request value is not acceptable to PayTR. Checked before anything is sent.
    #[error("Invalid PayTR {field}: {message}.")]
    Validation {
        /// The PayTR field name, such as `merchant_oid` or `email`.
        field: &'static str,
        /// What is wrong with it.
        message: String,
    },
    /// `PAYTR_MERCHANT_ID`, `PAYTR_MERCHANT_KEY` or `PAYTR_MERCHANT_SALT` is missing.
    #[error(
        "PayTR is not configured: set PAYTR_MERCHANT_ID, PAYTR_MERCHANT_KEY and PAYTR_MERCHANT_SALT (merchant panel, integration information page)."
    )]
    NotConfigured,
    /// get-token answered `{"status":"failed","reason":...}`.
    #[error("PayTR refused the payment token: {reason}")]
    TokenRejected {
        /// PayTR's reason, for example `Zorunlu alan degeri gecersiz: merchant_id`.
        reason: String,
    },
    /// The refund service answered `failed` or `error`.
    #[error("PayTR refund failed ({code}): {message}")]
    Refund {
        /// `err_no`.
        code: RefundErrorCode,
        /// `err_msg`, as PayTR sent it (often Turkish).
        message: String,
    },
    /// The status service answered `error`.
    #[error("PayTR status query failed ({code}): {message}")]
    Status {
        /// `err_no`.
        code: StatusErrorCode,
        /// `err_msg`, as PayTR sent it (often Turkish).
        message: String,
    },
    /// The callback's `hash` does not match its fields: it did not come from PayTR, or it was changed.
    #[error("The PayTR callback hash is invalid.")]
    InvalidHash,
    /// The callback is missing a field or has a malformed one.
    #[error("Invalid PayTR callback: {0}")]
    InvalidCallback(String),
    /// PayTR did not answer in time. For a refund, query the status before retrying: the refund may have gone through.
    #[error("PayTR did not answer in time.")]
    Timeout,
    /// The request never produced a usable answer (connection, TLS). The URL is stripped from the error.
    #[error("PayTR request failed: {0}")]
    Http(#[source] reqwest::Error),
    /// The request failed in a transport other than `reqwest`, such as the framework's HTTP client.
    #[error("PayTR request failed: {0}")]
    Transport(String),
    /// PayTR answered with something this crate does not understand.
    #[error("Unexpected PayTR response: {0}")]
    InvalidResponse(String),
    /// The settings are invalid, for example a malformed base URL.
    #[error("Invalid PayTR configuration: {0}")]
    Config(String),
}

impl From<reqwest::Error> for Error {
    fn from(error: reqwest::Error) -> Self {
        if error.is_timeout() {
            Self::Timeout
        } else {
            Self::Http(error.without_url())
        }
    }
}

impl Error {
    pub(crate) fn validation(field: &'static str, message: impl Into<String>) -> Self {
        Self::Validation {
            field,
            message: message.into(),
        }
    }

    /// Whether the outcome of the request is unknown (timeout or connection failure after sending). Before retrying a
    /// refund on such an error, ask [`status`](crate::PaytrClient::status) whether it already went through.
    #[must_use]
    pub fn is_outcome_unknown(&self) -> bool {
        matches!(self, Self::Timeout | Self::Http(_) | Self::Transport(_))
    }
}
