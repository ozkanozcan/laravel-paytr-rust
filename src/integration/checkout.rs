use ::laravel::http::{Json, Redirect};
use ::laravel::view::Html;
use serde::Serialize;

use crate::iframe::{IFRAME_ID, IframeToken, RESIZER_SCRIPT_URL};

/// What [`checkout_json`] sends to a front end that renders the iframe itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CheckoutPayload {
    /// The iframe token.
    pub token: String,
    /// The payment page, for the iframe `src`.
    pub iframe_url: String,
    /// PayTR's resizer script, to load before calling `iFrameResize({}, '#paytriframe')`.
    pub resizer_script_url: &'static str,
    /// The iframe `id` the resizer call expects.
    pub iframe_id: &'static str,
}

/// The payment page as HTML (PayTR's resizer script, the iframe and the resizer call), to send as a response or put
/// in a view with `View::with_html`.
pub fn checkout_html(token: &IframeToken) -> Html {
    Html::raw(token.html())
}

/// The payment page as JSON, for a single-page front end.
pub fn checkout_json(token: &IframeToken) -> Json<CheckoutPayload> {
    Json(CheckoutPayload {
        token: token.as_str().to_owned(),
        iframe_url: token.payment_url(),
        resizer_script_url: RESIZER_SCRIPT_URL,
        iframe_id: IFRAME_ID,
    })
}

/// A redirect to the payment page itself, for a full-page checkout without an iframe.
pub fn checkout_redirect(token: &IframeToken) -> Redirect {
    Redirect::to(token.payment_url())
}
