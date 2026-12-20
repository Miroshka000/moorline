/// The keyword of a config line (`Host`, `ProxyJump`…) as `ssh` splits it: up to the first
/// space or `=`. Empty for blank and comment lines.
pub(super) fn keyword(line: &str) -> &str {
    let line = line.trim_start();
    if line.starts_with('#') {
        return "";
    }
    line.split(|c: char| c.is_whitespace() || c == '=')
        .next()
        .unwrap_or_default()
}

/// Whether `line` starts with `word`, in any case.
pub(super) fn is_keyword(line: &str, word: &str) -> bool {
    keyword(line).eq_ignore_ascii_case(word)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_like_ssh() {
        for (line, word) in [
            ("Host a b", "Host"),
            ("  proxyjump=bastion", "proxyjump"),
            ("\tProxyCommand  nc %h %p", "ProxyCommand"),
            ("# Match host x", ""),
            ("   ", ""),
        ] {
            assert_eq!(keyword(line), word, "{line:?}");
        }
        assert!(is_keyword("MATCH all", "match"));
        assert!(!is_keyword("Matcher x", "match"));
    }
}
