/// Languages the UI is translated to.
pub const LANGUAGES: [&str; 2] = ["en", "ru"];

/// The UI language: the one chosen in settings, else the system's if translated, else English.
pub fn resolve_language(chosen: Option<&str>, system_locale: Option<&str>) -> &'static str {
    let wanted = chosen.or(system_locale).unwrap_or("en");
    let primary = wanted
        .split(['-', '_', '.'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    LANGUAGES
        .iter()
        .copied()
        .find(|lang| *lang == primary)
        .unwrap_or("en")
}

/// Switches every crate's texts (this app, the UI crates, gpui-component) to the language.
pub fn apply_language(chosen: Option<&str>) -> &'static str {
    let system = sys_locale::get_locale();
    let language = resolve_language(chosen, system.as_deref());
    rust_i18n::set_locale(language);
    language
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_setting_wins_over_the_system() {
        assert_eq!(resolve_language(Some("ru"), Some("en-US")), "ru");
        assert_eq!(resolve_language(Some("en"), Some("ru-RU")), "en");
    }

    #[test]
    fn the_system_locale_is_used_when_nothing_is_chosen() {
        assert_eq!(resolve_language(None, Some("ru-RU")), "ru");
        assert_eq!(resolve_language(None, Some("ru_RU.UTF-8")), "ru");
        assert_eq!(resolve_language(None, Some("de-DE")), "en");
        assert_eq!(resolve_language(None, None), "en");
    }
}
