#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GlobToken {
    AnyRun,
    AnyOne,
    Literal(char),
}

/// The tokens of a pattern, read lazily.
struct GlobTokens<'a> {
    chars: std::str::Chars<'a>,
}

impl Iterator for GlobTokens<'_> {
    type Item = GlobToken;

    fn next(&mut self) -> Option<GlobToken> {
        let c = self.chars.next()?;
        Some(match c {
            '*' => GlobToken::AnyRun,
            '?' => GlobToken::AnyOne,
            '\\' => GlobToken::Literal(self.chars.next().unwrap_or('\\')),
            other => GlobToken::Literal(other),
        })
    }
}

fn glob_tokens(pattern: &str) -> GlobTokens<'_> {
    GlobTokens {
        chars: pattern.chars(),
    }
}

/// True when the pattern has an unescaped `*` or `?`.
pub(super) fn has_wildcards(pattern: &str) -> bool {
    glob_tokens(pattern).any(|t| matches!(t, GlobToken::AnyRun | GlobToken::AnyOne))
}

/// Glob match of the whole `text`: `*` any run (also empty), `?` one character, `\x` literal `x`.
pub fn glob_match(pattern: &str, text: &str) -> bool {
    let text: Vec<char> = text.chars().collect();
    glob_match_chars(pattern, &text, false)
}

/// [`glob_match`] on text already split into chars; `ignore_case` compares letters without case.
pub(super) fn glob_match_chars(pattern: &str, text: &[char], ignore_case: bool) -> bool {
    let tokens: Vec<GlobToken> = glob_tokens(pattern).collect();
    let same = |p: char, t: char| p == t || (ignore_case && p.to_lowercase().eq(t.to_lowercase()));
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
            Some(GlobToken::Literal(c)) if same(*c, text[xi]) => {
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

    #[test]
    fn ignore_case_folds_letters_only_when_asked() {
        let text: Vec<char> = "C:/Users/Me/.SSH/id".chars().collect();
        assert!(glob_match_chars("*/.ssh/*", &text, true));
        assert!(!glob_match_chars("*/.ssh/*", &text, false));
        let cyrillic: Vec<char> = "ПУТЬ".chars().collect();
        assert!(glob_match_chars("путь", &cyrillic, true));
    }

    #[test]
    fn wildcards_are_found_unless_escaped() {
        assert!(has_wildcards("ls *"));
        assert!(has_wildcards("h?st"));
        assert!(!has_wildcards(r"a\*b\?c"));
        assert!(!has_wildcards("plain"));
    }
}
