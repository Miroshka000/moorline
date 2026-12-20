use super::invalid;
use crate::KResult;

/// Quote `word` as one POSIX shell word: `'...'`, each `'` written as `'\''`.
/// Fails on NUL, which no shell argument can carry.
pub fn quote_posix(word: &str) -> KResult<String> {
    if word.contains('\0') {
        return Err(invalid("argument", "contains NUL"));
    }
    let mut quoted = String::with_capacity(word.len() + 2);
    quoted.push('\'');
    for c in word.chars() {
        if c == '\'' {
            quoted.push_str(r"'\''");
        } else {
            quoted.push(c);
        }
    }
    quoted.push('\'');
    Ok(quoted)
}

/// Quote every word and join them with spaces: one command line, e.g.
/// `command_line(["docker", "logs", "--", container])`.
pub fn command_line<I, S>(words: I) -> KResult<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let quoted = words
        .into_iter()
        .map(|word| quote_posix(word.as_ref()))
        .collect::<KResult<Vec<_>>>()?;
    Ok(quoted.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::corpus::INJECTIONS;

    #[test]
    fn quote_wraps_in_single_quotes_and_escapes_quotes() {
        assert_eq!(quote_posix("").unwrap(), "''");
        assert_eq!(quote_posix("nginx").unwrap(), "'nginx'");
        assert_eq!(quote_posix("it's").unwrap(), r"'it'\''s'");
        assert_eq!(quote_posix("$(id)").unwrap(), "'$(id)'");
        assert_eq!(quote_posix("a\nb").unwrap(), "'a\nb'");
        assert!(quote_posix("a\0b").is_err());
    }

    #[test]
    fn quoted_words_only_contain_quotes_as_escapes() {
        for input in INJECTIONS {
            let quoted = quote_posix(input).unwrap();
            assert!(
                quoted.starts_with('\'') && quoted.ends_with('\''),
                "{input:?}"
            );
            let inner = &quoted[1..quoted.len() - 1];
            assert!(
                !inner.replace(r"'\''", "").contains('\''),
                "unescaped quote in {quoted:?}"
            );
        }
    }

    #[test]
    fn command_line_quotes_every_word() {
        let line = command_line(["docker", "logs", "--", "web; reboot"]).unwrap();
        assert_eq!(line, "'docker' 'logs' '--' 'web; reboot'");
    }

    #[cfg(unix)]
    #[test]
    fn real_sh_reads_quoted_words_back_unchanged() {
        for input in INJECTIONS {
            let script = format!("printf %s {}", quote_posix(input).unwrap());
            let out = std::process::Command::new("sh")
                .args(["-c", &script])
                .output()
                .unwrap();
            assert_eq!(String::from_utf8(out.stdout).unwrap(), *input);
        }
    }
}
