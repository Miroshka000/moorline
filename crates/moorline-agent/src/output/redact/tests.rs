use super::rules::RULES;
use super::*;
use std::borrow::Cow;

/// Fake secrets in the shapes the patterns look for. None of them is real.
const AWS_KEY: &str = "AKIAABCDEFGHIJKLMNOP";
const GITHUB_TOKEN: &str = "ghp_0123456789abcdefghijklmnopqrstuvwxyzAB";
const PEM: &str = "-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXktdjEAAAAA\nQUJDREVG\n-----END OPENSSH PRIVATE KEY-----";

fn assert_hidden(out: &str, secrets: &[&str]) {
    for secret in secrets {
        assert!(!out.contains(secret), "{secret} leaked:\n{out}");
    }
}

fn assert_kept(out: &str, kept: &[&str]) {
    for text in kept {
        assert!(out.contains(text), "{text} missing:\n{out}");
    }
}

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
    assert_hidden(
        &out,
        &[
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
        ],
    );
    assert_kept(
        &out,
        &[
            "DB_PASSWORD=«redacted»",
            "\"name\": \"web\"",
            "x=1",
            "example.com",
        ],
    );
}

#[test]
fn every_token_format_is_caught() {
    let tokens = [
        "glpat-ABCDEFGHIJKLMNOPQRST12",
        "github_pat_11ABCDEFG0123456789_abcdefghijklmnopqrstuvwxyz",
        "sk-proj-ABCDEFGHIJKLMNOPQRSTUVWX",
        "sk_live_ABCDEFGHIJKLMNOP1234",
        "AIzaSyA0123456789abcdefghijklmnopqrstuv",
        "npm_0123456789abcdefghijklmnopqrstuvwxyz",
        "pypi-AgEIcHlwaS5vcmcCJDAwMDAwMDAwLTAwMDAtMDAwMC0wMDAwLTAwMDAwMDAwMDAwMAACKlsz",
        "hf_ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefgh",
        "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U",
    ];
    for token in tokens {
        let out = redacted(&format!("value {token} end"));
        assert_eq!(out, format!("value {REDACTED} end"), "{token}");
    }
}

#[test]
fn yaml_headers_options_and_short_names_are_caught() {
    let text = "db:\n  password: hunter2\n  api_key: \"k3y-value\"\n\
                services:\n  web:\n    environment:\n      POSTGRES_PASSWORD: pgpass1\n\
                      - MYSQL_PWD=mypass2\n  secret_key_base: abcdef0123 # rails\n\
                cache: redis://:redispw3@cache:6379/0\n\
                > X-Api-Key: hdrkey4\ncurl -H 'Private-Token: glpw5' https://x\n\
                app --db-password dbpw6 --verbose\nspring.datasource.password: sprpw7\n\
                {\"headers\": {\"Authorization\": \"Bearer jsonbearer8\"}}\n\
                  password: \"quoted9\" # set by ops\n\
                env:\n  - name: DB_PASSWORD\n    value: k8spw10\n  - name: LOG_LEVEL\n    value: debug\n\
                PASSWORD='it''s11'\n";
    let out = redact(text);
    assert_hidden(
        &out,
        &[
            "hunter2",
            "k3y-value",
            "pgpass1",
            "mypass2",
            "abcdef0123",
            "redispw3",
            "hdrkey4",
            "glpw5",
            "dbpw6",
            "sprpw7",
            "jsonbearer8",
            "quoted9",
            "k8spw10",
            "s11",
        ],
    );
    assert_kept(
        &out,
        &[
            "password: «redacted»",
            "# rails",
            "redis://:«redacted»@cache:6379/0",
            "--verbose",
            "value: debug",
        ],
    );
}

/// No character of the (lower-case) secret survives outside the marker.
fn shows_secret(shown: &str, secret: &str) -> bool {
    shown
        .replace(REDACTED, "")
        .chars()
        .any(|c| secret.contains(c))
}

#[test]
fn a_cut_or_offset_piece_is_redacted_with_its_context() {
    let secret = "hunter2long";
    let line = format!("DB_PASSWORD={secret}\n");
    for cut in 1..line.len() {
        let (before, rest) = line.split_at(cut);
        let from_cursor = redact_piece(before, rest, "");
        assert!(
            !shows_secret(&from_cursor, secret),
            "cursor at {cut}: {from_cursor:?}"
        );
        let up_to_edge = redact_piece("", before, rest);
        assert!(
            !shows_secret(&up_to_edge, secret),
            "page end at {cut}: {up_to_edge:?}"
        );
    }
    let (head, tail) = GITHUB_TOKEN.split_at(10);
    assert_eq!(redact_piece("x ", head, tail), REDACTED);
    let rest = format!("{tail} y");
    assert_eq!(redact_piece(head, &rest, ""), format!("{REDACTED} y"));
}

#[test]
fn a_key_cut_in_two_pieces_is_redacted_in_both() {
    let (head, tail) = PEM.split_at(PEM.len() / 2);
    assert_eq!(
        redact(&format!("before\n{head}")),
        format!("before\n{REDACTED}")
    );
    assert_eq!(
        redact(&format!("{tail}\nafter")),
        format!("{REDACTED}\nafter")
    );
    let lines: Vec<&str> = PEM.lines().collect();
    let before = format!("{}\n{}\n", lines[0], lines[1]);
    assert_eq!(redact_piece(&before, lines[2], ""), REDACTED);
}

#[test]
fn plain_text_and_code_stay_as_they_are() {
    for text in [
        "load average: 0.42, 0.37, 0.30",
        "password = os.environ[\"DB_PASSWORD\"]",
        "    password: str",
        "    password: Optional[str] = None",
        "  password: string;",
        "fn login(password: &str) -> bool",
        "tokenizer loaded in 3 ms",
        "TOKENIZERS_PARALLELISM=false",
        "max_tokens: 1024",
        "secretName: web-tls",
        "error: token: expired",
        "POSTGRES_PASSWORD_FILE=/run/secrets/db",
        "POSTGRES_PASSWORD: ${POSTGRES_PASSWORD}",
        "PWD=/home/deploy\nOLDPWD=/srv",
        "-----BEGIN PUBLIC KEY-----",
        "postgres://app@db:5432/app",
        "http://[::1]:8080/health",
        "{\"token_type\": \"Bearer\", \"expires_in\": 3600}",
        "docker login --username ci --password-stdin registry.example.com",
        "pg_dump --no-password shop",
    ] {
        assert!(matches!(redact(text), Cow::Borrowed(_)), "{text}");
    }
}

#[test]
fn redacting_twice_changes_nothing_more() {
    let once = redacted("API_KEY=abc PASSWORD='x y'\npassword: hunter2");
    assert_eq!(
        once,
        "API_KEY=«redacted» PASSWORD=«redacted»\npassword: «redacted»"
    );
    assert_eq!(redacted(&once), once);
}
