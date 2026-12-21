//! What the settings offer to choose from, and settings values as the journal writes them.

use crate::agent_modes::{MODES, mode_key, mode_label};
use moorline_api::agent::{AgentMode, LocalAccessMode};
use moorline_api::settings::{Density, ThemeMode};
use rust_i18n::t;

const LOCAL_ACCESS_MODES: [LocalAccessMode; 2] = [LocalAccessMode::Ask, LocalAccessMode::Auto];

/// System, light, dark.
pub fn theme_choices() -> [(ThemeMode, String); 3] {
    [
        (ThemeMode::System, t!("settings.theme_system").into_owned()),
        (ThemeMode::Light, t!("settings.theme_light").into_owned()),
        (ThemeMode::Dark, t!("settings.theme_dark").into_owned()),
    ]
}

/// Compact, comfortable, spacious.
pub fn density_choices() -> [(Density, String); 3] {
    [
        (
            Density::Compact,
            t!("settings.density_compact").into_owned(),
        ),
        (
            Density::Comfortable,
            t!("settings.density_comfortable").into_owned(),
        ),
        (
            Density::Spacious,
            t!("settings.density_spacious").into_owned(),
        ),
    ]
}

/// The system's language (`None`) and every translation under its own name, so anyone can find
/// theirs.
pub fn language_choices() -> [(Option<&'static str>, String); 3] {
    [
        (None, t!("settings.language_system").into_owned()),
        (Some("en"), "English".to_owned()),
        (Some("ru"), "Русский".to_owned()),
    ]
}

/// The agent modes, strictest first.
pub fn mode_choices() -> Vec<(AgentMode, String)> {
    MODES
        .into_iter()
        .map(|mode| (mode, mode_label(mode)))
        .collect()
}

/// Files on this computer: ask or auto.
pub fn local_access_choices() -> [(LocalAccessMode, String); 2] {
    LOCAL_ACCESS_MODES.map(|mode| (mode, local_access_label(mode)))
}

/// The local access mode in the UI's words.
pub fn local_access_label(mode: LocalAccessMode) -> String {
    match mode {
        LocalAccessMode::Ask => t!("settings.local_ask"),
        LocalAccessMode::Auto => t!("settings.local_auto"),
    }
    .into_owned()
}

/// The local access mode as the journal writes it.
pub fn local_access_key(mode: LocalAccessMode) -> &'static str {
    match mode {
        LocalAccessMode::Ask => "ask",
        LocalAccessMode::Auto => "auto",
    }
}

/// The agent mode the journal writes as `key`.
pub fn mode_from_key(key: &str) -> Option<AgentMode> {
    MODES.into_iter().find(|mode| mode_key(*mode) == key)
}

/// The local access mode the journal writes as `key`.
pub fn local_access_from_key(key: &str) -> Option<LocalAccessMode> {
    LOCAL_ACCESS_MODES
        .into_iter()
        .find(|mode| local_access_key(*mode) == key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_of_the_journal_reads_back() {
        for mode in MODES {
            assert_eq!(mode_from_key(mode_key(mode)), Some(mode));
        }
        for mode in LOCAL_ACCESS_MODES {
            assert_eq!(local_access_from_key(local_access_key(mode)), Some(mode));
        }
        assert_eq!(mode_from_key("sometimes"), None);
        assert_eq!(local_access_from_key("sometimes"), None);
    }
}
