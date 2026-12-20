//! Inputs an agent might use to break out of a remote command. The tests of `shell` (quoting,
//! validators) and `agent::rules` (simple commands) use it, and so do other crates' e2e tests
//! through feature `test-support` (`moorline_testkit::corpus`): an entry added here reaches all
//! of them.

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
    use std::collections::HashSet;

    #[test]
    fn all_yields_every_entry_once() {
        let entries: Vec<&str> = all().collect();
        assert_eq!(entries.len(), SHELL_SYNTAX.len() + OPTION_LIKE.len());
        let unique: HashSet<&str> = entries.iter().copied().collect();
        assert_eq!(unique.len(), entries.len(), "duplicate entry");
    }

    #[test]
    fn every_entry_fits_in_one_argv_word() {
        // e2e tests send each entry through a real command line, where NUL cannot travel.
        for entry in all() {
            assert!(!entry.is_empty() && !entry.contains('\0'), "{entry:?}");
        }
    }
}
