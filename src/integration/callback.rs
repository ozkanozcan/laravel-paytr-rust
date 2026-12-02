use ::laravel::db::{self, values};
use ::laravel::http::{Middleware, Next, Request, Response};

use crate::callback::{CALLBACK_RESPONSE, Callback, CallbackForm};
use crate::client::PaytrClient;
use crate::error::Error;
use crate::integration::events::{PaymentFailed, PaymentSucceeded};
use crate::types::PaymentStatus;

/// What [`record_callback`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallbackOutcome {
    /// The first callback for this `merchant_oid`: it was stored and its event fired.
    Processed,
    /// A repeat: the `merchant_oid` was already processed, nothing changed and no event fired.
    Duplicate,
}

/// The callback fields of a multipart body, which has no raw bytes to parse.
#[::laravel::input]
#[validate(anyone)]
struct MultipartCallback {
    merchant_oid: Option<String>,
    status: Option<String>,
    total_amount: Option<String>,
    hash: Option<String>,
    failed_reason_code: Option<String>,
    failed_reason_msg: Option<String>,
    test_mode: Option<String>,
    payment_type: Option<String>,
    currency: Option<String>,
    payment_amount: Option<String>,
}

/// Read the callback form from a request whose input is loaded (handlers always are; middleware must call
/// `request.load_input()` first) and verify its hash with the configured store.
///
/// The raw body is parsed, not the framework's input, so input middleware (trimming, empty strings to null) cannot
/// change the values the hash is checked over.
///
/// # Errors
///
/// `400` for a missing field or an invalid hash, `500` when PayTR is not configured.
pub async fn verify_request(request: &Request) -> ::laravel::Result<Callback> {
    let client = ::laravel::resolve::<PaytrClient>().await?;

    let form = match request.content() {
        Some(body) => CallbackForm::from_urlencoded(body),
        None => {
            let input: MultipartCallback = request
                .parse()
                .map_err(|_| ::laravel::abort_with(400, "Invalid PayTR callback."))?;

            CallbackForm::from_pairs(
                [
                    ("merchant_oid", input.merchant_oid),
                    ("status", input.status),
                    ("total_amount", input.total_amount),
                    ("hash", input.hash),
                    ("failed_reason_code", input.failed_reason_code),
                    ("failed_reason_msg", input.failed_reason_msg),
                    ("test_mode", input.test_mode),
                    ("payment_type", input.payment_type),
                    ("currency", input.currency),
                    ("payment_amount", input.payment_amount),
                ]
                .into_iter()
                .filter_map(|(key, value)| value.map(|value| (key, value))),
            )
        }
    };

    form.and_then(|form| {
        let result = client.verify_callback(&form);

        if let Err(error) = &result {
            tracing::warn!(merchant_oid = form.get("merchant_oid"), %error, "paytr: callback rejected");
        }

        result
    })
    .map_err(|error| match error {
        Error::InvalidHash => ::laravel::abort_with(400, "PayTR callback rejected: invalid hash."),
        Error::InvalidCallback(_) => ::laravel::abort_with(400, "PayTR callback rejected: invalid fields."),
        other => ::laravel::Error::new(500, other),
    })
}

/// Store a verified callback in `paytr_payments` and fire [`PaymentSucceeded`] or [`PaymentFailed`], at most once per
/// `merchant_oid`.
///
/// The row is inserted with a unique `merchant_oid` inside a transaction, and the event's listeners run inside the
/// same transaction. So:
///
/// - two deliveries at the same time cannot both win: the second waits for the first and finds the row;
/// - when a listener fails, the row rolls back and the error propagates, so PayTR's next attempt fires the event
///   again;
/// - once the transaction commits, every later delivery is a [`CallbackOutcome::Duplicate`].
///
/// # Errors
///
/// A database error or a failing listener. Answer PayTR with an error then (not `OK`), so it retries.
pub async fn record_callback(callback: &Callback) -> ::laravel::Result<CallbackOutcome> {
    db::transaction(async |_| {
        let now = ::laravel::now().timestamp();
        let inserted = db::table("paytr_payments")
            .insert_or_ignore(values! {
                merchant_oid: callback.merchant_oid.as_str().to_owned(),
                status: callback.status.as_str(),
                total_amount: to_i64(callback.total_amount.minor())?,
                payment_amount: callback.payment_amount.map(|amount| to_i64(amount.minor())).transpose()?,
                currency: callback.currency.map(|currency| currency.as_str().to_owned()),
                payment_type: callback.payment_type.as_ref().map(|kind| kind.as_str().to_owned()),
                test_mode: callback.test_mode,
                failed_reason_code: callback.failed_reason_code.as_ref().map(|code| code.as_str().to_owned()),
                failed_reason_msg: callback.failed_reason_msg.clone(),
                processed_at: now,
                created_at: now,
                updated_at: now,
            })
            .await?;

        if inserted == 0 {
            return Ok(CallbackOutcome::Duplicate);
        }

        match callback.status {
            PaymentStatus::Success => {
                PaymentSucceeded {
                    callback: callback.clone(),
                }
                .dispatch()
                .await?;
            }
            PaymentStatus::Failed => {
                PaymentFailed {
                    callback: callback.clone(),
                }
                .dispatch()
                .await?;
            }
        }

        Ok(CallbackOutcome::Processed)
    })
    .await
}

fn to_i64(minor: u64) -> ::laravel::Result<i64> {
    i64::try_from(minor).map_err(|_| ::laravel::abort_with(400, "PayTR callback rejected: amount out of range."))
}

/// The callback route handler: verify the hash, record the result once, fire the event, answer `OK`.
///
/// Register it on a `POST` route outside CSRF protection (an `api` route, or `without_middleware` for
/// `PreventRequestForgery`), and enter that URL as the callback URL ("Bildirim URL") in the PayTR merchant panel:
///
/// ```ignore
/// routing.api(|route| {
///     route.post("/paytr/callback", laravel_paytr::handle_callback);
/// });
/// ```
///
/// A repeated callback is answered `OK` without firing anything. An invalid hash gets a `400`; a database or listener
/// failure gets a `500`, and PayTR retries. When [`VerifyPaytrCallback`] ran first, its verified callback is reused.
///
/// # Errors
///
/// See [`verify_request`] and [`record_callback`].
pub async fn handle_callback(request: Request) -> ::laravel::Result<&'static str> {
    let callback = match request.extension::<Callback>() {
        Some(callback) => callback.clone(),
        None => verify_request(&request).await?,
    };

    let outcome = record_callback(&callback).await?;

    tracing::info!(
        merchant_oid = %callback.merchant_oid,
        status = %callback.status,
        duplicate = outcome == CallbackOutcome::Duplicate,
        "paytr: callback handled"
    );

    Ok(CALLBACK_RESPONSE)
}

/// Middleware that refuses a callback without a valid hash (`400`) and stores the verified [`Callback`] in the
/// request extensions, for an application that handles callbacks itself:
///
/// ```ignore
/// async fn paytr_callback(request: Request) -> laravel::Result<&'static str> {
///     let callback = request.extension::<laravel_paytr::Callback>().or_abort(500)?;
///     // Look up the order, check callback.total_amount, update it once...
///     Ok(laravel_paytr::CALLBACK_RESPONSE)
/// }
///
/// route.post("/paytr/callback", paytr_callback).middleware(VerifyPaytrCallback);
/// ```
///
/// Your handler then owns idempotency: PayTR repeats a callback until it gets `OK`, so act only on the first one per
/// `merchant_oid` (or call [`record_callback`]) and answer `OK` to the rest.
#[derive(Debug, Clone, Copy, Default)]
pub struct VerifyPaytrCallback;

impl Middleware for VerifyPaytrCallback {
    async fn handle(&self, mut request: Request, next: Next) -> ::laravel::Result<Response> {
        request.load_input().await?;

        let callback = verify_request(&request).await?;
        request.extensions_mut().insert(callback);

        Ok(next.run(request).await)
    }
}
