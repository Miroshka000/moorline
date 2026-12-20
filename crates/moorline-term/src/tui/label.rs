//! Button labels: one text, or one text per locale (`{ en = "Save", ru = "Сохранить" }`).

use super::error::ButtonProblem;
use serde::Deserialize;
use std::collections::BTreeMap;

/// Locale every localized label must have.
const FALLBACK_LOCALE: &str = "en";

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(untagged)]
pub(super) enum Label {
    Text(String),
    Localized(BTreeMap<String, String>),
}

impl Label {
    /// Why the label cannot be shown, if it cannot.
    pub(super) fn problem(&self) -> Option<ButtonProblem> {
        match self {
            Label::Text(text) if text.trim().is_empty() => Some(ButtonProblem::EmptyLabel),
            Label::Localized(texts) if !texts.contains_key(FALLBACK_LOCALE) => {
                Some(ButtonProblem::NoFallbackLabel(FALLBACK_LOCALE))
            }
            Label::Localized(texts) if texts.values().any(|text| text.trim().is_empty()) => {
                Some(ButtonProblem::EmptyLabel)
            }
            _ => None,
        }
    }

    /// The text for `locale`: the exact locale (`pt-BR`), its language (`pt`), then English.
    pub(super) fn resolve(&self, locale: &str) -> String {
        let texts = match self {
            Label::Text(text) => return text.clone(),
            Label::Localized(texts) => texts,
        };
        let wanted = locale.replace('_', "-").to_ascii_lowercase();
        let language = wanted.split('-').next().unwrap_or_default();
        let find = |code: &str| {
            texts
                .iter()
                .find(|(key, _)| key.replace('_', "-").eq_ignore_ascii_case(code))
                .map(|(_, text)| text.clone())
        };
        find(&wanted)
            .or_else(|| find(language))
            .or_else(|| find(FALLBACK_LOCALE))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_resolve_by_locale_then_language_then_english() {
        let label = Label::Localized(BTreeMap::from([
            ("en".to_owned(), "Save".to_owned()),
            ("ru".to_owned(), "Сохранить".to_owned()),
            ("pt-BR".to_owned(), "Salvar".to_owned()),
        ]));
        assert_eq!(label.resolve("ru"), "Сохранить");
        assert_eq!(label.resolve("ru-RU"), "Сохранить");
        assert_eq!(label.resolve("pt_br"), "Salvar");
        assert_eq!(label.resolve("de"), "Save");
        assert_eq!(Label::Text("Quit".into()).resolve("ru"), "Quit");
        assert!(label.problem().is_none());
        let no_english = Label::Localized(BTreeMap::from([("ru".into(), "Выход".into())]));
        assert!(no_english.problem().is_some());
        assert!(Label::Text(" ".into()).problem().is_some());
    }
}
