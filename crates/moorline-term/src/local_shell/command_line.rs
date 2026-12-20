//! Splitting a program setting such as `wsl.exe -d Ubuntu` or `"C:\Program Files\x.exe" -l`
//! into arguments.

/// Words of a command line: whitespace separates, `"…"` and `'…'` group; a backslash escapes
/// only where it is not a path separator (`escapes`, Unix).
pub(super) fn split_command_line(line: &str, escapes: bool) -> Result<Vec<String>, String> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut quote = None;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(open), c) if c == open => quote = None,
            (Some('"') | None, '\\') if escapes => {
                let escaped = chars.next().ok_or("ends with a backslash")?;
                word.get_or_insert_default().push(escaped);
            }
            (Some(_), c) => word.get_or_insert_default().push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                word.get_or_insert_default();
            }
            (None, c) if c.is_whitespace() => words.extend(word.take()),
            (None, c) => word.get_or_insert_default().push(c),
        }
    }
    if quote.is_some() {
        return Err("unclosed quote".to_owned());
    }
    words.extend(word);
    Ok(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_lines_split_like_a_shell() {
        let split = |line| split_command_line(line, true);
        assert_eq!(split("bash -l").unwrap(), ["bash", "-l"]);
        assert_eq!(
            split(r#"ssh -o "Proxy Command" 'a b' c\ d"#).unwrap(),
            ["ssh", "-o", "Proxy Command", "a b", "c d"]
        );
        assert_eq!(split("x ''").unwrap(), ["x", ""]);
        assert!(split("echo \"oops").is_err());
        assert_eq!(
            split_command_line(r#""C:\Program Files\Git\bin\bash.exe" --login"#, false).unwrap(),
            [r"C:\Program Files\Git\bin\bash.exe", "--login"]
        );
    }
}
