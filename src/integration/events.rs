use ::laravel::event::Event;

use crate::callback::Callback;

/// PayTR reported an approved payment. Fired once per `merchant_oid`, by the first verified callback.
///
/// Listeners run inside the transaction that records the callback (`#[event(at_dispatch)]`): when a listener fails,
/// the record rolls back, PayTR gets an error instead of `OK` and sends the callback again, so the event fires again.
/// Keep listeners short (mark the order paid, dispatch a queued job for emails and the rest).
///
/// Before fulfilling, compare `callback.total_amount` (it can be higher than the order total with instalments) and the
/// currency with the order you stored when you created the payment.
#[derive(Debug, Clone, Event)]
#[event(at_dispatch)]
pub struct PaymentSucceeded {
    /// The verified callback.
    pub callback: Callback,
}

/// PayTR reported a payment that was not approved. Fired once per `merchant_oid`; see
/// [`PaymentSucceeded`] for how listeners run.
#[derive(Debug, Clone, Event)]
#[event(at_dispatch)]
pub struct PaymentFailed {
    /// The verified callback, with `failed_reason_code` and `failed_reason_msg`.
    pub callback: Callback,
}
