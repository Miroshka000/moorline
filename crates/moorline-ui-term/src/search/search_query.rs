//! What the search bar looks for, compiled once per search.

use regex::{Regex, RegexBuilder};

/// Compiled-size limit for a typed pattern: a huge repetition must not eat the memory.
const REGEX_SIZE_LIMIT: usize = 1 << 20;

/// The query of the search bar: text or a regex, with or without case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SearchQuery {
    pub text: String,
    pub regex: bool,
    pub case_sensitive: bool,
}

impl SearchQuery {
    /// The query as a regex; `None` when it is empty or does not compile.
    pub(crate) fn compile(&self) -> Option<Regex> {
        if self.text.is_empty() {
            return None;
        }
        let source = if self.regex {
            self.text.clone()
        } else {
            regex::escape(&self.text)
        };
        let compiled = RegexBuilder::new(&source)
            .case_insensitive(!self.case_sensitive)
            .size_limit(REGEX_SIZE_LIMIT)
            .build();
        if compiled.is_err() {
            // The pattern stays out of the log: it is whatever the user typed.
            tracing::debug!("search pattern does not compile");
        }
        compiled.ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(text: &str, regex: bool, case_sensitive: bool) -> SearchQuery {
        SearchQuery {
            text: text.to_owned(),
            regex,
            case_sensitive,
        }
    }

    #[test]
    fn plain_text_is_literal_and_case_is_optional() {
        let plain = query("a.b", false, false).compile().unwrap();
        assert!(plain.is_match("A.B"));
        assert!(!plain.is_match("axb"));
        let exact = query("a.b", false, true).compile().unwrap();
        assert!(!exact.is_match("A.B"));
        assert!(query("a.b", true, false).compile().unwrap().is_match("axb"));
    }

    #[test]
    fn empty_and_broken_patterns_find_nothing() {
        assert!(query("", false, false).compile().is_none());
        assert!(query("(", true, false).compile().is_none());
        assert!(query("x{99999}{99999}", true, false).compile().is_none());
    }
}
