//! Secret-looking values in tool results and audit records become [`REDACTED`], so they never
//! reach the model or the log. The patterns aim at precision: a false positive corrupts what the
//! model reads, so `fs_write` refuses content that still carries the marker.

use regex::Regex;
use std::borrow::Cow;
use std::sync::LazyLock;

/// What replaces a secret.
pub const REDACTED: &str = "«redacted»";

/// Names whose `name=value` or `"name": "value"` value is a secret.
const SECRET_NAME: &str = r"[A-Za-z0-9_.-]*(?i:password|passwd|passphrase|secret|token|api[_-]?key|access[_-]?key|private[_-]?key|credentials?)[A-Za-z0-9_.-]*";

/// `-----BEGIN … PRIVATE KEY-----` (RSA, EC, OpenSSH, PKCS#8, encrypted, PGP).
const PEM_BEGIN: &str = r"-----BEGIN [A-Z0-9 ]*PRIVATE KEY(?: BLOCK)?-----";
const PEM_END: &str = r"-----END [A-Z0-9 ]*PRIVATE KEY(?: BLOCK)?-----";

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

struct Rule {
    pattern: Regex,
    replacement: String,
}

impl Rule {
    fn new(pattern: &str, replacement: &str) -> Self {
        Self {
            // Invariant: every pattern is a constant of this file and `rules_compile` builds them
            // all, so a typo fails the tests, never a user's call.
            pattern: Regex::new(pattern).expect("constant redaction pattern"),
            replacement: replacement.to_owned(),
        }
    }
}

/// Applied in this order: whole keys first, then halves of a key cut at a chunk boundary (a job's
/// output is read in pieces), then tokens and `name=value` pairs.
static RULES: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    vec![
        Rule::new(&format!("(?s){PEM_BEGIN}.*?{PEM_END}"), REDACTED),
        Rule::new(&format!(r"(?s)\A.*?{PEM_END}"), REDACTED),
        Rule::new(&format!(r"(?s){PEM_BEGIN}.*\z"), REDACTED),
        Rule::new(&TOKENS.join("|"), REDACTED),
        // `scheme://user:password@host`
        Rule::new(
            r"(?i)\b([a-z][a-z0-9+.-]*://[^/\s:@]+:)[^/\s@]+@",
            &format!("${{1}}{REDACTED}@"),
        ),
        Rule::new(
            r"(?i)\b(authorization:\s*(?:bearer|basic|token|digest)\s+)[^\s'\x22]+",
            &format!("${{1}}{REDACTED}"),
        ),
        // `PASSWORD=x`, `--token=x`, `?api_key=x&`: no blanks around `=`, as in env files,
        // command lines and URLs (code with `password = x` is left alone).
        Rule::new(
            &format!(r"\b({SECRET_NAME}=)(?:'[^'\n]*'|\x22[^\x22\n]*\x22|[^\s'\x22&;,]+)"),
            &format!("${{1}}{REDACTED}"),
        ),
        // `"password": "x"` in JSON.
        Rule::new(
            &format!(r#"("{SECRET_NAME}"\s*:\s*)"(?:[^"\\\n]|\\.)*""#),
            &format!("${{1}}\"{REDACTED}\""),
        ),
    ]
});

/// `text` with every secret-looking value replaced by [`REDACTED`].
pub fn redact(text: &str) -> Cow<'_, str> {
    let mut current = Cow::Borrowed(text);
    for rule in RULES.iter() {
        if let Cow::Owned(changed) = rule
            .pattern
            .replace_all(&current, rule.replacement.as_str())
        {
            current = Cow::Owned(changed);
        }
    }
    current
}

/// [`redact`] into an owned string.
pub fn redacted(text: &str) -> String {
    redact(text).into_owned()
}

/// The text before a piece of a longer text ends inside a private key: its last `BEGIN … PRIVATE
/// KEY` has no `END` after it. A piece read from there holds key lines without any marker.
pub fn inside_private_key(before: &str) -> bool {
    let last = |re: &Regex| re.find_iter(before).last().map(|m| m.start());
    match (last(&PEM_BEGIN_RE), last(&PEM_END_RE)) {
        (Some(begin), Some(end)) => begin > end,
        (Some(_), None) => true,
        (None, _) => false,
    }
}

/// [`redacted`] for a piece of a longer text (a page, a chunk of output) that may start inside
/// a private key: then everything up to the key's end is redacted too.
pub fn redacted_piece(piece: &str, inside_key: bool) -> String {
    if inside_key {
        // A synthetic beginning lets the key rules take the piece's key lines along.
        redacted(&format!("-----BEGIN PRIVATE KEY-----\n{piece}"))
    } else {
        redacted(piece)
    }
}

static PEM_BEGIN_RE: LazyLock<Regex> =
    // Invariant: a constant pattern, compiled by `pieces_inside_a_key_are_redacted`.
    LazyLock::new(|| Regex::new(PEM_BEGIN).expect("constant key pattern"));
static PEM_END_RE: LazyLock<Regex> =
    // Invariant: a constant pattern, compiled by `pieces_inside_a_key_are_redacted`.
    LazyLock::new(|| Regex::new(PEM_END).expect("constant key pattern"));

#[cfg(test)]
mod tests {
    use super::*;

    /// Fake secrets in the shapes the patterns look for. None of them is real.
    const AWS_KEY: &str = "AKIAABCDEFGHIJKLMNOP";
    const GITHUB_TOKEN: &str = "ghp_0123456789abcdefghijklmnopqrstuvwxyzAB";
    const PEM: &str = "-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjEAAAAA\nQUJDREVG\n-----END OPENSSH PRIVATE KEY-----";

    #[test]
    fn rules_compile() {
        assert!(RULES.len() >= 8);
    }

    #[test]
    fn keys_tokens_and_passwords_are_redacted() {
        let text = format!(
            "key:\n{PEM}\nid={AWS_KEY}\ntoken {GITHUB_TOKEN}\nDB_PASSWORD=hunter2\n\
             curl --password=s3cr3t https://admin:pa55@example.com/x?api_key=abc&x=1\n\
             {{\"client_secret\": \"zzz\", \"name\": \"web\"}}\n\
             Authorization: Bearer abc.def.ghi\nslack xoxb-1234567890-abcdefghij\n\
             anthropic sk-ant-api03-0123456789abcdefghijklmn\n"
        );
        let out = redact(&text);
        for secret in [
            "b3BlbnNzaC1rZXktdjEAAAAA",
            AWS_KEY,
            GITHUB_TOKEN,
            "hunter2",
            "s3cr3t",
            "pa55",
            "abc&",
            "zzz",
            "abc.def.ghi",
            "xoxb-1234567890",
            "sk-ant-api03",
        ] {
            assert!(!out.contains(secret), "{secret} leaked:\n{out}");
        }
        for kept in [
            "DB_PASSWORD=«redacted»",
            "\"name\": \"web\"",
            "x=1",
            "example.com",
        ] {
            assert!(out.contains(kept), "{kept} missing:\n{out}");
        }
    }

    #[test]
    fn a_key_cut_in_two_chunks_is_redacted_in_both() {
        let (head, tail) = PEM.split_at(PEM.len() / 2);
        assert_eq!(
            redact(&format!("before\n{head}")),
            format!("before\n{REDACTED}")
        );
        assert_eq!(
            redact(&format!("{tail}\nafter")),
            format!("{REDACTED}\nafter")
        );
    }

    #[test]
    fn pieces_inside_a_key_are_redacted() {
        let lines: Vec<&str> = PEM.lines().collect();
        let before = format!("{}\n{}\n", lines[0], lines[1]);
        assert!(inside_private_key(&before));
        assert!(!inside_private_key(PEM));
        assert!(!inside_private_key("plain log"));
        assert_eq!(redacted_piece(lines[2], true), REDACTED);
        let rest = format!("{}\n{}\nnext line", lines[2], lines[3]);
        assert_eq!(
            redacted_piece(&rest, true),
            format!("{REDACTED}\nnext line")
        );
        assert_eq!(redacted_piece("next line", false), "next line");
    }

    #[test]
    fn plain_text_and_code_stay_as_they_are() {
        for text in [
            "load average: 0.42, 0.37, 0.30",
            "password = os.environ[\"DB_PASSWORD\"]",
            "    password: str",
            "tokenizer loaded in 3 ms",
            "-----BEGIN PUBLIC KEY-----",
        ] {
            assert!(matches!(redact(text), Cow::Borrowed(_)), "{text}");
        }
    }

    #[test]
    fn redacting_twice_changes_nothing_more() {
        let once = redacted("API_KEY=abc PASSWORD='x y'");
        assert_eq!(once, "API_KEY=«redacted» PASSWORD=«redacted»");
        assert_eq!(redacted(&once), once);
    }
}
