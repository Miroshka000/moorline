//! Names of two letters for the folded column.

use std::collections::BTreeSet;

/// Two characters for each label, different from each other as long as there are any left:
/// `web-1` and `web-2` become `W1` and `W2`, `backup` and `bastion` become `BA` and `BS`.
pub fn short_names<'a>(labels: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut taken = BTreeSet::new();
    labels
        .into_iter()
        .map(|label| {
            let candidates = candidates(label);
            let free = candidates.iter().find(|name| !taken.contains(*name));
            let name = free.or(candidates.first()).cloned().unwrap_or_default();
            taken.insert(name.clone());
            name
        })
        .collect()
}

/// The short names a label may get, best first: its first letter with the start of its last
/// word, then with every other letter in turn.
fn candidates(label: &str) -> Vec<String> {
    let words: Vec<&str> = label
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    let mut letters = words.iter().flat_map(|word| word.chars());
    let Some(first) = letters.next() else {
        return Vec::new();
    };
    let last_word = words.last().filter(|_| words.len() > 1);
    let second = last_word.and_then(|word| word.chars().next());
    let names: Vec<String> = second
        .into_iter()
        .chain(letters)
        .map(|second| format!("{first}{second}").to_uppercase())
        .collect();
    if names.is_empty() {
        vec![first.to_uppercase().collect()]
    } else {
        names
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_that_start_alike_get_different_names() {
        let labels = ["db-1", "web-1", "web-2", "backup", "bastion", "staging"];
        assert_eq!(short_names(labels), ["D1", "W1", "W2", "BA", "BS", "ST"]);
    }

    #[test]
    fn odd_labels_still_get_something() {
        assert_eq!(
            short_names(["x", "сервер почты", "---", ""]),
            ["X", "СП", "", ""]
        );
        assert_eq!(
            short_names(["ab", "ab"]),
            ["AB", "AB"],
            "nothing is left to tell them apart"
        );
    }
}
