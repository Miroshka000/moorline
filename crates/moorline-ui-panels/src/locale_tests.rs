//! Both locales have every key the code uses, and no others.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Prefixes of this crate's translation keys.
const SECTIONS: &[&str] = &[
    "common",
    "units",
    "error",
    "keys",
    "sftp",
    "transfers",
    "forwards",
    "docker",
    "snippets",
    "import",
    "hosts",
    "modes",
    "known_hosts",
    "logs",
    "colors",
];

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// `key: value` lines of a flat locale file; fails on a key listed twice.
fn locale_keys(name: &str) -> BTreeSet<String> {
    let path = crate_dir().join("locales").join(name);
    let text = std::fs::read_to_string(&path).unwrap();
    let mut keys = BTreeSet::new();
    for line in text
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#'))
    {
        let (key, _) = line
            .split_once(':')
            .unwrap_or_else(|| panic!("{name}: {line}"));
        if key == "_version" {
            continue;
        }
        assert!(keys.insert(key.to_owned()), "{name}: {key} twice");
    }
    keys
}

/// String literals like `"sftp.name"` anywhere in the sources (direct `t!` calls and keys kept
/// in constants alike).
fn keys_in_sources() -> BTreeSet<String> {
    let mut files = Vec::new();
    collect_rust_files(&crate_dir().join("src"), &mut files);
    let mut keys = BTreeSet::new();
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        // Every `"` may open a literal: no quote counting, so raw strings cannot shift it.
        let candidates = text
            .match_indices('"')
            .filter_map(|(at, _)| text[at + 1..].split_once('"').map(|(literal, _)| literal));
        for literal in candidates {
            let is_key = literal.split_once('.').is_some_and(|(section, rest)| {
                SECTIONS.contains(&section)
                    && !rest.is_empty()
                    && rest
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c == '_' || c.is_ascii_digit())
            });
            if is_key {
                keys.insert(literal.to_owned());
            }
        }
    }
    keys
}

fn collect_rust_files(dir: &Path, files: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            collect_rust_files(&path, files);
        } else if path.extension().is_some_and(|e| e == "rs") {
            files.push(path);
        }
    }
}

#[test]
fn english_and_russian_have_the_same_keys() {
    let (en, ru) = (locale_keys("en.yml"), locale_keys("ru.yml"));
    let only_en: Vec<_> = en.difference(&ru).collect();
    let only_ru: Vec<_> = ru.difference(&en).collect();
    assert!(
        only_en.is_empty() && only_ru.is_empty(),
        "en only: {only_en:?}, ru only: {only_ru:?}"
    );
}

#[test]
fn every_key_in_the_code_is_translated_and_none_is_left_over() {
    let en = locale_keys("en.yml");
    let used = keys_in_sources();
    let missing: Vec<_> = used.difference(&en).collect();
    assert!(missing.is_empty(), "not in locales: {missing:?}");
    let unused: Vec<_> = en.difference(&used).collect();
    assert!(unused.is_empty(), "not used: {unused:?}");
}

#[test]
fn russian_texts_are_really_translated() {
    for key in [
        "sftp.this_computer",
        "hosts.bypass_question",
        "modes.read_only",
    ] {
        let ru = rust_i18n::t!(key, locale = "ru");
        let en = rust_i18n::t!(key, locale = "en");
        assert_ne!(ru, en, "{key}");
    }
}
