//! The iFrame payment page.

use std::fmt;

use serde::Serialize;

use crate::error::{Error, Result};

/// The iFrame payment page: `https://www.paytr.com/odeme/guvenli/{token}`.
pub const PAYMENT_PAGE_URL: &str = "https://www.paytr.com/odeme/guvenli/";

/// PayTR's iframe resizer script, which grows the iframe to its content.
pub const RESIZER_SCRIPT_URL: &str = "https://www.paytr.com/js/iframeResizer.min.js";

/// The `id` of the iframe [`IframeToken::html`] renders.
pub const IFRAME_ID: &str = "paytriframe";

/// The token get-token returned: it opens the payment page for one payment.
///
/// Only ASCII letters and digits are accepted, so it is safe in a URL and in HTML.
#[derive(Clone, PartialEq, Eq, Hash, Serialize)]
#[serde(transparent)]
pub struct IframeToken(String);

impl fmt::Debug for IframeToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("IframeToken").field(&self.0).finish()
    }
}

impl IframeToken {
    /// Wrap a token.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidResponse`] unless it is 1 to 256 ASCII letters and digits.
    pub fn new(token: impl Into<String>) -> Result<Self> {
        let token = token.into();

        if token.is_empty() || token.len() > 256 || !token.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
            return Err(Error::InvalidResponse(
                "the iframe token is not alphanumeric".to_owned(),
            ));
        }

        Ok(Self(token))
    }

    /// The token.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The payment page URL, for the iframe `src` or a full-page redirect.
    #[must_use]
    pub fn payment_url(&self) -> String {
        format!("{PAYMENT_PAGE_URL}{}", self.0)
    }

    /// The markup PayTR documents for embedding the payment page: its resizer script, the iframe and the resizer
    /// call.
    #[must_use]
    pub fn html(&self) -> String {
        self.render(None)
    }

    /// [`html`](Self::html) with a `nonce` on both script tags, for a Content Security Policy with `script-src
    /// 'nonce-...'`. The policy must also allow `https://www.paytr.com` in `script-src` and `frame-src`.
    #[must_use]
    pub fn html_with_nonce(&self, nonce: &str) -> String {
        self.render(Some(nonce))
    }

    fn render(&self, nonce: Option<&str>) -> String {
        let nonce = nonce
            .map(|nonce| format!(" nonce=\"{}\"", escape_html(nonce)))
            .unwrap_or_default();
        let src = escape_html(&self.payment_url());

        format!(
            "<script src=\"{RESIZER_SCRIPT_URL}\"{nonce}></script>\n\
             <iframe src=\"{src}\" id=\"{IFRAME_ID}\" frameborder=\"0\" scrolling=\"no\" style=\"width: 100%;\"></iframe>\n\
             <script{nonce}>iFrameResize({{}}, '#{IFRAME_ID}');</script>"
        )
    }
}

/// Escape text for an HTML attribute or element.
#[must_use]
pub fn escape_html(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());

    for character in value.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#x27;"),
            other => escaped.push(other),
        }
    }

    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_must_be_alphanumeric() {
        assert!(IframeToken::new("28cc613c3d7633cfa4ed").is_ok());
        assert!(IframeToken::new("abc\"><script>").is_err());
        assert!(IframeToken::new("../x").is_err());
        assert!(IframeToken::new("").is_err());
    }

    #[test]
    fn renders_the_documented_markup() {
        let html = IframeToken::new("abc123").unwrap().html();

        assert!(html.contains("<script src=\"https://www.paytr.com/js/iframeResizer.min.js\"></script>"));
        assert!(html.contains("src=\"https://www.paytr.com/odeme/guvenli/abc123\""));
        assert!(html.contains("id=\"paytriframe\""));
        assert!(html.contains("iFrameResize({}, '#paytriframe');"));
    }

    #[test]
    fn the_nonce_is_escaped() {
        let html = IframeToken::new("abc").unwrap().html_with_nonce("n\"><x");

        assert!(html.contains("nonce=\"n&quot;&gt;&lt;x\""));
        assert!(!html.contains("n\"><x"));
    }
}
