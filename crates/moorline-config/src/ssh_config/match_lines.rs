/// What a `Match` block means for the import: its host and user conditions are followed as in
/// `ssh`; conditions that would run a command or look at the network count as false.
const MATCH_NOTE: &str = "`Match` is followed only through its host and user conditions; \
                          `exec` and the other conditions count as false";

/// 1-based numbers of the lines of `text` that start a `Match` block.
pub(super) fn match_lines(text: &str) -> Vec<usize> {
    text.lines()
        .enumerate()
        .filter(|(_, line)| {
            let keyword = line
                .trim_start()
                .split(|c: char| c.is_whitespace() || c == '=')
                .next()
                .unwrap_or_default();
            keyword.eq_ignore_ascii_case("match")
        })
        .map(|(index, _)| index + 1)
        .collect()
}

/// Warnings for the `Match` blocks: by line in the file itself, once for those in included files.
pub(super) fn match_warnings(text: &str, blocks: usize) -> Vec<String> {
    let lines = match_lines(text);
    let mut warnings: Vec<String> = lines
        .iter()
        .map(|line| format!("line {line}: {MATCH_NOTE}"))
        .collect();
    if blocks > lines.len() {
        warnings.push(format!("included files: {MATCH_NOTE}"));
    }
    warnings
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_match_keywords_only() {
        let text =
            "Host a\n  # Match comment\nMatch host x\n  match=all\nHost matcher\n\tMATCH exec y\n";
        assert_eq!(match_lines(text), [3, 4, 6]);
        let warnings = match_warnings(text, 3);
        assert_eq!(warnings.len(), 3);
        assert!(warnings[0].starts_with("line 3: `Match` is followed only"));
        let more = match_warnings(text, 4);
        assert!(more.last().unwrap().starts_with("included files: "));
    }
}
