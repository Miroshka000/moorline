#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GlobToken {
    AnyRun,
    AnyOne,
    Literal(char),
}

fn glob_tokens(pattern: &str) -> Vec<GlobToken> {
    let mut tokens = Vec::with_capacity(pattern.len());
    let mut chars = pattern.chars();
    while let Some(c) = chars.next() {
        tokens.push(match c {
            '*' => GlobToken::AnyRun,
            '?' => GlobToken::AnyOne,
            '\\' => GlobToken::Literal(chars.next().unwrap_or('\\')),
            other => GlobToken::Literal(other),
        });
    }
    tokens
}

/// True when the pattern has an unescaped `*` or `?`.
pub(super) fn has_wildcards(pattern: &str) -> bool {
    glob_tokens(pattern)
        .iter()
        .any(|t| matches!(t, GlobToken::AnyRun | GlobToken::AnyOne))
}

/// Glob match of the whole `text`: `*` any run (also empty), `?` one character, `\x` literal `x`.
pub fn glob_match(pattern: &str, text: &str) -> bool {
    let tokens = glob_tokens(pattern);
    let text: Vec<char> = text.chars().collect();
    let (mut ti, mut xi) = (0, 0);
    // Last `*` seen: (its token index, the text index it currently stops at).
    let mut backtrack: Option<(usize, usize)> = None;
    while xi < text.len() {
        match tokens.get(ti) {
            Some(GlobToken::AnyRun) => {
                backtrack = Some((ti, xi));
                ti += 1;
            }
            Some(GlobToken::AnyOne) => {
                ti += 1;
                xi += 1;
            }
            Some(GlobToken::Literal(c)) if *c == text[xi] => {
                ti += 1;
                xi += 1;
            }
            _ => match backtrack {
                Some((star, stop)) => {
                    ti = star + 1;
                    xi = stop + 1;
                    backtrack = Some((star, stop + 1));
                }
                None => return false,
            },
        }
    }
    tokens[ti..].iter().all(|t| *t == GlobToken::AnyRun)
}

/// Escapes `*`, `?` and `\` so the glob matches `text` literally.
pub fn glob_escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '*' | '?' | '\\') {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glob_star_question_and_escapes() {
        assert!(glob_match(
            "systemctl status *",
            "systemctl status nginx.service"
        ));
        assert!(glob_match("*", ""));
        assert!(glob_match("a*b*c", "aXbYbZc"));
        assert!(!glob_match("a*b*c", "aXbYbZ"));
        assert!(glob_match("/etc/nginx/*", "/etc/nginx/sites/a.conf"));
        assert!(glob_match("h?st", "host"));
        assert!(!glob_match("h?st", "hst"));
        assert!(glob_match(r"a\*b", "a*b"));
        assert!(!glob_match(r"a\*b", "aXb"));
        assert!(glob_match("путь/*", "путь/файл"));
        assert!(!glob_match("uptime", "uptime -p"));
    }

    #[test]
    fn escape_round_trips_through_match() {
        for text in ["plain", "a*b", "what?", r"C:\Users\x", "*?\\"] {
            assert!(glob_match(&glob_escape(text), text), "{text}");
        }
        assert!(!glob_match(&glob_escape("a*b"), "aXb"));
    }
}
