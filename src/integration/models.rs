use ::laravel::model::model;
use ::laravel::time::Timestamp;

/// A processed PayTR callback: one row per `merchant_oid`, written by [`record_callback`](super::record_callback)
/// the first time PayTR reports the result. The `paytr_payments` table is created by the package's migration.
///
/// The row is the idempotency key: a repeated callback finds it and only answers `OK`. It stores what PayTR sent,
/// not your order; keep your own order table and update it from the events.
#[model(table = "paytr_payments")]
pub struct PaytrPayment {
    pub id: i64,
    /// The order id.
    pub merchant_oid: String,
    /// `success` or `failed`.
    pub status: String,
    /// The amount collected, in minor units.
    pub total_amount: i64,
    /// The amount sent to get-token, in minor units, when PayTR sent it.
    pub payment_amount: Option<i64>,
    /// `TL`, `EUR`, `USD`, `GBP` or `RUB`, when PayTR sent it.
    pub currency: Option<String>,
    /// `card` or `eft`, when PayTR sent it.
    pub payment_type: Option<String>,
    /// Whether it was a test payment.
    #[default]
    pub test_mode: bool,
    /// Why a failed payment was not approved.
    pub failed_reason_code: Option<String>,
    /// PayTR's explanation of a failure.
    pub failed_reason_msg: Option<String>,
    /// When the callback was processed.
    pub processed_at: Timestamp,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl PaytrPayment {
    /// Whether the payment succeeded.
    #[must_use]
    pub fn is_success(&self) -> bool {
        self.status == "success"
    }
}
