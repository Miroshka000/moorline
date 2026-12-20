//! What a link click may open. Targets come from the remote, so only `http`/`https` URLs open,
//! and the URL the browser gets is the normalized one the user saw (IDN hosts in punycode).

use crate::display_text::escape_for_display;
use url::Url;

/// Longest URL shown in the UI (characters).
const MAX_SHOWN_CHARS: usize = 300;

/// Where a link came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LinkSource {
    /// OSC 8: the remote chose both the text and the hidden target.
    Hyperlink,
    /// A URL printed as text: what is on screen is the target.
    Text,
}

/// A link under the pointer or clicked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LinkTarget {
    raw: String,
    source: LinkSource,
    /// Normalized `http(s)` URL; `None` for anything else.
    openable: Option<String>,
    has_credentials: bool,
}

impl LinkTarget {
    pub(crate) fn new(raw: &str, source: LinkSource) -> Self {
        let parsed = Url::parse(raw)
            .ok()
            .filter(|url| matches!(url.scheme(), "http" | "https") && url.host().is_some());
        Self {
            raw: raw.to_owned(),
            source,
            has_credentials: parsed
                .as_ref()
                .is_some_and(|url| !url.username().is_empty() || url.password().is_some()),
            openable: parsed.map(String::from),
        }
    }

    /// The URL to hand to the browser, if this link may open at all.
    pub(crate) fn openable_url(&self) -> Option<&str> {
        self.openable.as_deref()
    }

    /// Whether a click must show the URL and wait for "Open": hidden targets, user info in the
    /// URL (`https://bank.com@evil.example`) and text that normalizes differently (IDN).
    pub(crate) fn needs_confirmation(&self) -> bool {
        self.source == LinkSource::Hyperlink
            || self.has_credentials
            || self.openable.as_deref() != Some(self.raw.as_str())
    }

    /// The target as shown to the user: the normalized URL, or the raw text escaped.
    pub(crate) fn display(&self) -> String {
        escape_for_display(
            self.openable.as_deref().unwrap_or(&self.raw),
            MAX_SHOWN_CHARS,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_http_and_https_open() {
        for raw in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "ssh://host",
            "mailto:a@b.c",
            "https://",
            "not a url",
        ] {
            assert_eq!(
                LinkTarget::new(raw, LinkSource::Hyperlink).openable_url(),
                None
            );
        }
        let link = LinkTarget::new("https://example.com/a b", LinkSource::Hyperlink);
        assert_eq!(link.openable_url(), Some("https://example.com/a%20b"));
    }

    #[test]
    fn plain_urls_open_directly_unless_they_hide_something() {
        let plain = LinkTarget::new("https://example.com/docs", LinkSource::Text);
        assert!(!plain.needs_confirmation());
        assert!(
            LinkTarget::new("https://example.com/docs", LinkSource::Hyperlink).needs_confirmation()
        );
        let credentials = LinkTarget::new("https://bank.com@evil.example/", LinkSource::Text);
        assert!(credentials.needs_confirmation());
        let idn = LinkTarget::new("https://аpple.com/", LinkSource::Text);
        assert!(idn.needs_confirmation());
        assert!(
            idn.display().starts_with("https://xn--"),
            "{}",
            idn.display()
        );
    }

    #[test]
    fn display_escapes_what_cannot_open() {
        let link = LinkTarget::new("file:///tmp/\u{202e}gpj.exe", LinkSource::Hyperlink);
        assert_eq!(link.display(), "file:///tmp/\\u{202e}gpj.exe");
    }
}
