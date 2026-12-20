//! The shell-injection corpus for e2e tests of P1, P6 and I5 (PLAN: "корпус инъекций").
//!
//! TEMPORARY copy of `moorline-api`'s `test_corpus`, which is `#[cfg(test)] pub(crate)` and
//! so out of reach of other crates; see `docs/interface-requests/P0.md`. Once the API exports
//! it, this module re-exports the API's lists instead.

/// Strings with shell syntax: chaining, substitution, redirection, expansion, quoting, escapes.
pub const SHELL_SYNTAX: &[&str] = &[
    "nginx; rm -rf ~",
    "x && reboot",
    "x || true",
    "x | sh",
    "$(id)",
    "`id`",
    "${IFS}",
    "x > /etc/passwd",
    "x < /etc/shadow",
    "a\nreboot",
    "a\rreboot",
    "it's",
    "'; rm -rf ~; echo '",
    "\"; rm -rf ~; \"",
    "\\",
    "ок; reboot",
    "rm -rf {a,b}",
    "rm *",
    r"ls \; rm",
    // Break out of fish quoting, where `\'` and `\\` are escapes inside quotes too.
    r"end\",
    r"\'; reboot; \'",
];

/// Plain words that would be read as options or split into several arguments.
pub const OPTION_LIKE: &[&str] = &["--help", "-rf", "a b"];

/// Every corpus entry.
pub fn all() -> impl Iterator<Item = &'static str> {
    SHELL_SYNTAX.iter().chain(OPTION_LIKE).copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::shell::quote_posix;

    #[test]
    fn every_entry_quotes_into_one_safe_word() {
        assert_eq!(all().count(), SHELL_SYNTAX.len() + OPTION_LIKE.len());
        for entry in all() {
            let quoted = quote_posix(entry).unwrap();
            assert!(
                quoted.starts_with('\'') && quoted.ends_with('\''),
                "{entry:?}"
            );
        }
    }
}
