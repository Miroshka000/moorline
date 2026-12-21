/// `line` is words made by `quote_posix`, one space apart: `'…'` pieces with neither `'` nor
/// `\` inside, joined in a word by `\'` or `\\`.
pub fn is_quoted_words(line: &str) -> bool {
    let mut chars = line.chars();
    let mut in_word = false;
    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some('\\') | None => return false,
                        Some(_) => {}
                    }
                }
                in_word = true;
            }
            '\\' if in_word => {
                if !matches!(chars.next(), Some('\'' | '\\')) {
                    return false;
                }
            }
            ' ' if in_word => in_word = false,
            _ => return false,
        }
    }
    in_word
}
