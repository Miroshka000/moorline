//! Every text the app shows exists in English and Russian.

use std::collections::BTreeSet;
use std::path::Path;

const EN: &str = include_str!("../../locales/en.yml");
const RU: &str = include_str!("../../locales/ru.yml");

/// Keys of a `_version: 1` locale file (`key: "text"` per line).
fn keys(file: &str) -> BTreeSet<String> {
    file.lines()
        .filter_map(|line| line.split_once(':'))
        .map(|(key, _)| key.trim().to_owned())
        .filter(|key| !key.is_empty() && !key.starts_with('#') && key != "_version")
        .collect()
}

/// `section.name`: what a translation key looks like (other literals after `t!(` are not keys).
fn is_key(text: &str) -> bool {
    text.contains('.')
        && text
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.')
}

/// Keys passed to `t!("…")` in the sources, also when the literal is on the next line.
fn used_keys(dir: &Path, found: &mut BTreeSet<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            used_keys(&path, found);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            let source = std::fs::read_to_string(&path).unwrap_or_default();
            for (start, _) in source.match_indices("t!(") {
                let preceded = source[..start].chars().next_back();
                if preceded.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                    continue;
                }
                let rest = source[start + 3..].trim_start();
                let key = rest
                    .strip_prefix('"')
                    .and_then(|literal| literal.find('"').map(|end| &literal[..end]));
                if let Some(key) = key.filter(|key| is_key(key)) {
                    found.insert(key.to_owned());
                }
            }
        }
    }
}

#[test]
fn english_and_russian_have_the_same_keys() {
    let (en, ru) = (keys(EN), keys(RU));
    let only_en: Vec<_> = en.difference(&ru).collect();
    let only_ru: Vec<_> = ru.difference(&en).collect();
    assert!(only_en.is_empty(), "missing in ru.yml: {only_en:?}");
    assert!(only_ru.is_empty(), "missing in en.yml: {only_ru:?}");
}

#[test]
fn every_key_in_the_code_is_translated() {
    let mut used = BTreeSet::new();
    used_keys(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut used,
    );
    assert!(used.len() > 100, "the scan found the keys");
    let known = keys(EN);
    let missing: Vec<_> = used.difference(&known).collect();
    assert!(
        missing.is_empty(),
        "missing in the locale files: {missing:?}"
    );
}

#[test]
fn both_languages_are_built_in() {
    // An explicit locale: the global one belongs to the test that switches it.
    let russian = rust_i18n::t!("unlock.unlock", locale = "ru").into_owned();
    let english = rust_i18n::t!("unlock.unlock", locale = "en").into_owned();
    assert_eq!(russian, "Разблокировать");
    assert_eq!(english, "Unlock");
}
