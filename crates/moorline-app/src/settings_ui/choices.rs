//! Settings values as the keys of their dropdowns, and back.

use crate::agent_modes::{MODES, mode_key, mode_label};
use gpui::SharedString;
use moorline_api::agent::{AgentMode, LocalAccessMode};
use moorline_api::settings::{Density, ThemeMode};
use rust_i18n::t;

/// `(key, label)` pairs of a dropdown.
pub type Options = Vec<(SharedString, SharedString)>;

/// The language key of "follow the system".
pub const SYSTEM_LANGUAGE: &str = "system";

fn option(key: &'static str, label: impl Into<String>) -> (SharedString, SharedString) {
    (
        SharedString::new_static(key),
        SharedString::from(label.into()),
    )
}

/// The theme dropdown: system, light, dark.
pub fn theme_options() -> Options {
    vec![
        option("system", t!("settings.theme_system")),
        option("light", t!("settings.theme_light")),
        option("dark", t!("settings.theme_dark")),
    ]
}

/// The theme as its dropdown key.
pub fn theme_key(theme: ThemeMode) -> &'static str {
    match theme {
        ThemeMode::System => "system",
        ThemeMode::Light => "light",
        ThemeMode::Dark => "dark",
    }
}

/// The theme of a dropdown key.
pub fn theme_from_key(key: &str) -> Option<ThemeMode> {
    [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark]
        .into_iter()
        .find(|theme| theme_key(*theme) == key)
}

/// The density dropdown: compact, comfortable, spacious.
pub fn density_options() -> Options {
    vec![
        option("compact", t!("settings.density_compact")),
        option("comfortable", t!("settings.density_comfortable")),
        option("spacious", t!("settings.density_spacious")),
    ]
}

/// The density as its dropdown key.
pub fn density_key(density: Density) -> &'static str {
    match density {
        Density::Compact => "compact",
        Density::Comfortable => "comfortable",
        Density::Spacious => "spacious",
    }
}

/// The density of a dropdown key.
pub fn density_from_key(key: &str) -> Option<Density> {
    [Density::Compact, Density::Comfortable, Density::Spacious]
        .into_iter()
        .find(|density| density_key(*density) == key)
}

/// Languages under their own names, so anyone can find theirs.
pub fn language_options() -> Options {
    vec![
        option(SYSTEM_LANGUAGE, t!("settings.language_system")),
        option("en", "English"),
        option("ru", "Русский"),
    ]
}

/// The language as its dropdown key (`system` when none is chosen).
pub fn language_key(language: Option<&str>) -> &str {
    language.unwrap_or(SYSTEM_LANGUAGE)
}

/// The chosen language of a dropdown key; `Some(None)` follows the system.
pub fn language_from_key(key: &str) -> Option<Option<String>> {
    match key {
        SYSTEM_LANGUAGE => Some(None),
        "en" | "ru" => Some(Some(key.to_owned())),
        _ => None,
    }
}

/// The agent mode dropdown, strictest first.
pub fn mode_options() -> Options {
    MODES
        .iter()
        .map(|mode| option(mode_key(*mode), mode_label(*mode)))
        .collect()
}

/// The agent mode of a dropdown key.
pub fn mode_from_key(key: &str) -> Option<AgentMode> {
    MODES.into_iter().find(|mode| mode_key(*mode) == key)
}

/// Files on this computer: ask or auto.
pub fn local_access_options() -> Options {
    vec![
        option("ask", t!("settings.local_ask")),
        option("auto", t!("settings.local_auto")),
    ]
}

/// The local access mode as its dropdown key.
pub fn local_access_key(mode: LocalAccessMode) -> &'static str {
    match mode {
        LocalAccessMode::Ask => "ask",
        LocalAccessMode::Auto => "auto",
    }
}

/// The local access mode of a dropdown key.
pub fn local_access_from_key(key: &str) -> Option<LocalAccessMode> {
    [LocalAccessMode::Ask, LocalAccessMode::Auto]
        .into_iter()
        .find(|mode| local_access_key(*mode) == key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_option_key_reads_back() {
        for (key, _) in theme_options() {
            assert!(theme_from_key(&key).is_some(), "{key}");
        }
        for (key, _) in density_options() {
            assert!(density_from_key(&key).is_some(), "{key}");
        }
        for (key, _) in language_options() {
            assert!(language_from_key(&key).is_some(), "{key}");
        }
        for (key, _) in mode_options() {
            assert!(mode_from_key(&key).is_some(), "{key}");
        }
        for (key, _) in local_access_options() {
            assert!(local_access_from_key(&key).is_some(), "{key}");
        }
        assert_eq!(theme_from_key("sepia"), None);
        assert_eq!(language_from_key("de"), None);
    }

    #[test]
    fn system_language_is_no_language() {
        assert_eq!(language_from_key(SYSTEM_LANGUAGE), Some(None));
        assert_eq!(language_key(None), SYSTEM_LANGUAGE);
        assert_eq!(language_key(Some("ru")), "ru");
    }
}
