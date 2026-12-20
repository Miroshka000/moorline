//! Inputs an agent might use to break out of a remote command, shared by the tests of
//! `shell` (quoting, validators) and `agent::rules` (simple commands).

/// Strings with shell syntax: chaining, substitution, redirection, expansion, quoting, escapes.
pub(crate) const SHELL_SYNTAX: &[&str] = &[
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
pub(crate) const OPTION_LIKE: &[&str] = &["--help", "-rf", "a b"];

/// Every corpus entry.
pub(crate) fn all() -> impl Iterator<Item = &'static str> {
    SHELL_SYNTAX.iter().chain(OPTION_LIKE).copied()
}
