//! The patterns. Each rule finds a value to hide: its group `v` (or `w`), or the whole match
//! when it has none; group `n` is the name of a setting, for rules that have one.

use super::values::{code_or_placeholder, names_a_place, placeholder};
use regex::Regex;
use std::sync::LazyLock;

/// A character of a setting's name.
const NAME_CHAR: &str = "[A-Za-z0-9_.-]";
/// Words that make a name secret when they end it or a separator follows them: `DB_PASSWORD`,
/// `apiKey`, `client_secret`, `SECRET_KEY_BASE`; not `max_tokens`, `tokenizer` or `secretName`.
const SECRET_WORD: &str = r"(?i:password|passwd|passphrase|secret[_-]?key|secret|token|api[_-]?key|access[_-]?key|private[_-]?key|credentials?)";
/// Short words that count only after a separator: `MYSQL_PWD`, `DB_PASS`; not `PWD` or `bypass`.
const SHORT_SECRET_WORD: &str = "(?i:pwd|pass|pw)";

/// Formats of well-known tokens and keys.
const TOKENS: &[&str] = &[
    // AWS access key ids.
    r"\b(?:A3T[A-Z0-9]|AKIA|ASIA|AGPA|AIDA|AROA|AIPA|ANPA|ANVA)[A-Z0-9]{16}\b",
    // GitHub, GitLab, Slack.
    r"\bgh[pousr]_[A-Za-z0-9]{36,255}\b",
    r"\bgithub_pat_[A-Za-z0-9_]{22,255}\b",
    r"\bglpat-[A-Za-z0-9_-]{20,}",
    r"\bxox[abposr]-[A-Za-z0-9-]{10,}",
    // OpenAI, Anthropic, Stripe, Google, npm, PyPI, Hugging Face.
    r"\bsk-(?:ant-|proj-|live-)?[A-Za-z0-9_-]{20,}",
    r"\b(?:sk|rk)_(?:live|test)_[A-Za-z0-9]{16,}",
    r"\bAIza[0-9A-Za-z_-]{35}",
    r"\bnpm_[A-Za-z0-9]{36}\b",
    r"\bpypi-[A-Za-z0-9_-]{50,}",
    r"\bhf_[A-Za-z0-9]{30,}\b",
    // JSON Web Tokens.
    r"\beyJ[A-Za-z0-9_-]{10,}\.eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}",
];

/// A double-quoted value with escapes, a single-quoted one, on one line.
const QUOTED: &str = r#""(?:[^"\\\n]|\\.)*"|'(?:[^'\n]|'')*'"#;

pub(super) struct Rule {
    pub pattern: Regex,
    /// True when the match is not a secret after all: gets the name (or "") and the value.
    pub keep: fn(&str, &str) -> bool,
}

impl Rule {
    fn new(pattern: &str, keep: fn(&str, &str) -> bool) -> Self {
        Self {
            // Invariant: every pattern is built from the constants of this file and
            // `rules_compile` builds them all, so a typo fails the tests, never a user's call.
            pattern: Regex::new(pattern).expect("constant redaction pattern"),
            keep,
        }
    }
}

fn secret_name() -> String {
    format!(
        "(?P<n>(?:{NAME_CHAR}*{SECRET_WORD}|{NAME_CHAR}*[_.-]{SHORT_SECRET_WORD})(?:[_.-]{NAME_CHAR}*)?)"
    )
}

fn never(_name: &str, _value: &str) -> bool {
    false
}

fn setting_placeholder(name: &str, value: &str) -> bool {
    names_a_place(name) || placeholder(value)
}

/// `--no-password x`: the value is the next argument, not a password.
fn option_placeholder(name: &str, value: &str) -> bool {
    let negated = name.len() > 3 && name[..3].eq_ignore_ascii_case("no-");
    negated || setting_placeholder(name, value)
}

fn setting_in_code(name: &str, value: &str) -> bool {
    names_a_place(name) || code_or_placeholder(value)
}

/// `X-Api-Key: …` in a header; a name without `-` (`token: expired` in a log) is left alone.
fn header_in_code(name: &str, value: &str) -> bool {
    !name.contains('-') || setting_in_code(name, value)
}

pub(super) static RULES: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    let name = secret_name();
    vec![
        Rule::new(&TOKENS.join("|"), never),
        // `scheme://user:password@host`, also with no user (`redis://:pw@host`).
        Rule::new(
            r"(?i)\b[a-z][a-z0-9+.-]*://[^/\s:@]*:(?P<v>[^/\s@]+)@",
            setting_placeholder,
        ),
        // `Authorization: Bearer x`, also as a JSON or YAML key.
        Rule::new(
            r#"(?i)\b(?:proxy-)?authorization["']?[ \t]*:[ \t]*["']?(?:bearer|basic|token|digest|negotiate)[ \t]+(?P<v>[^\s'"]+)"#,
            never,
        ),
        // `PASSWORD=x`, `--token=x`, `?api_key=x&`: no blanks around `=`, as in env files,
        // command lines and URLs (code with `password = x` is left alone).
        Rule::new(
            &format!(r#"\b{name}=(?P<v>{QUOTED}|[^\s'"&;,]+)"#),
            setting_placeholder,
        ),
        // `--password x` on a command line (`ps aux` shows other processes' arguments).
        Rule::new(
            &format!(r#"(?:^|[\s'"])--{name}[ \t]+(?P<v>[^\s'"-][^\s'"]*)"#),
            option_placeholder,
        ),
        // `"password": "x"` in JSON.
        Rule::new(
            &format!(r#""{name}"[ \t]*:[ \t]*"(?P<v>(?:[^"\\\n]|\\.)*)""#),
            setting_placeholder,
        ),
        // `password: x` and `- API_KEY: "x"` in YAML: a quoted value, or the rest of the line
        // without a comment.
        Rule::new(
            &format!(
                r#"(?m)^[ \t]*(?:-[ \t]+)?["']?{name}["']?[ \t]*:[ \t]+(?:(?P<v>{QUOTED})|(?P<w>[^\s#'"][^\r\n]*?)(?:[ \t]+#[^\n]*)?[ \t\r]*$)"#
            ),
            setting_in_code,
        ),
        // Kubernetes `env`: `- name: DB_PASSWORD` and `value: x` on the next line.
        Rule::new(
            &format!(
                r#"(?m)^[ \t]*(?:-[ \t]+)?name:[ \t]*["']?{name}["']?[ \t\r]*\n[ \t]*value:[ \t]+(?:(?P<v>{QUOTED})|(?P<w>[^\s#'"][^\r\n]*?)(?:[ \t]+#[^\n]*)?[ \t\r]*$)"#
            ),
            setting_in_code,
        ),
        // `X-Api-Key: x` anywhere on a line (curl -v, `-H 'Private-Token: x'`).
        Rule::new(
            &format!(r#"\b{name}[ \t]*:[ \t]*(?P<v>{QUOTED}|[^\s'",;]+)"#),
            header_in_code,
        ),
    ]
});
