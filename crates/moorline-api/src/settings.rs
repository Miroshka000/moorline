//! App preferences that are neither secret nor security-relevant: look, fonts, language,
//! transfer parallelism.
//! Stored in `<config_dir>/moorline/settings.toml` by `moorline-config`. Agent permissions
//! live in the vault instead (`HostStore::agent_settings`).

use crate::KResult;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};

pub const DEFAULT_TERMINAL_FONT: &str = "JetBrains Mono";
pub const DEFAULT_TERMINAL_FONT_SIZE: f32 = 13.0;
pub const DEFAULT_SCROLLBACK_LINES: u32 = 100_000;
/// Files copied at once; FileZilla defaults to 2 and allows 10.
pub const DEFAULT_TRANSFER_PARALLEL_FILES: u32 = 4;
pub const MAX_TRANSFER_PARALLEL_FILES: u32 = 10;
/// SSH connections opened per host just for transfers.
pub const DEFAULT_TRANSFER_CONNECTIONS_PER_HOST: u32 = 2;
pub const MAX_TRANSFER_CONNECTIONS_PER_HOST: u32 = 8;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Density {
    Compact,
    #[default]
    Comfortable,
    Spacious,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: ThemeMode,
    /// `#rrggbb`; `None` = the theme's accent.
    pub accent: Option<String>,
    pub density: Density,
    /// UI font family; `None` = the system font.
    pub ui_font: Option<String>,
    pub terminal_font: String,
    pub terminal_font_size: f32,
    pub ligatures: bool,
    /// `en` or `ru`; `None` = the system language.
    pub language: Option<String>,
    pub scrollback_lines: u32,
    /// Files copied at once, 1..=`MAX_TRANSFER_PARALLEL_FILES`.
    pub transfer_parallel_files: u32,
    /// Dedicated SSH connections per host for transfers, 1..=`MAX_TRANSFER_CONNECTIONS_PER_HOST`.
    pub transfer_connections_per_host: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::default(),
            accent: None,
            density: Density::default(),
            ui_font: None,
            terminal_font: DEFAULT_TERMINAL_FONT.to_owned(),
            terminal_font_size: DEFAULT_TERMINAL_FONT_SIZE,
            ligatures: true,
            language: None,
            scrollback_lines: DEFAULT_SCROLLBACK_LINES,
            transfer_parallel_files: DEFAULT_TRANSFER_PARALLEL_FILES,
            transfer_connections_per_host: DEFAULT_TRANSFER_CONNECTIONS_PER_HOST,
        }
    }
}

impl Settings {
    /// Files copied at once, kept within 1..=`MAX_TRANSFER_PARALLEL_FILES`.
    pub fn parallel_files(&self) -> u32 {
        self.transfer_parallel_files
            .clamp(1, MAX_TRANSFER_PARALLEL_FILES)
    }

    /// Transfer connections per host, kept within 1..=`MAX_TRANSFER_CONNECTIONS_PER_HOST`.
    pub fn connections_per_host(&self) -> u32 {
        self.transfer_connections_per_host
            .clamp(1, MAX_TRANSFER_CONNECTIONS_PER_HOST)
    }
}

/// `settings.toml`. Implemented by `moorline-config`.
#[async_trait]
pub trait SettingsStore: Send + Sync + 'static {
    fn get(&self) -> Settings;
    /// Persist and publish `CoreEvent::SettingsChanged`.
    async fn update(&self, settings: Settings) -> KResult<()>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transfer_parallelism_stays_in_range() {
        let mut s = Settings::default();
        assert_eq!(s.parallel_files(), DEFAULT_TRANSFER_PARALLEL_FILES);
        assert_eq!(
            s.connections_per_host(),
            DEFAULT_TRANSFER_CONNECTIONS_PER_HOST
        );
        s.transfer_parallel_files = 0;
        s.transfer_connections_per_host = 99;
        assert_eq!(s.parallel_files(), 1);
        assert_eq!(s.connections_per_host(), MAX_TRANSFER_CONNECTIONS_PER_HOST);
    }

    #[test]
    fn old_settings_files_get_the_new_defaults() {
        let s: Settings = serde_json::from_str(r#"{"theme":"dark"}"#).unwrap();
        assert_eq!(s.theme, ThemeMode::Dark);
        assert_eq!(s.transfer_parallel_files, DEFAULT_TRANSFER_PARALLEL_FILES);
    }
}
