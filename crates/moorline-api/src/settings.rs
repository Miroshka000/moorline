//! App preferences that are neither secret nor security-relevant: look, fonts, language.
//! Stored in `<config_dir>/moorline/settings.toml` by `moorline-config`. Agent permissions
//! live in the vault instead (`HostStore::agent_settings`).

use crate::KResult;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};

pub const DEFAULT_TERMINAL_FONT: &str = "JetBrains Mono";
pub const DEFAULT_TERMINAL_FONT_SIZE: f32 = 13.0;
pub const DEFAULT_SCROLLBACK_LINES: u32 = 100_000;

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
        }
    }
}

/// `settings.toml`. Implemented by `moorline-config`.
#[async_trait]
pub trait SettingsStore: Send + Sync + 'static {
    fn get(&self) -> Settings;
    /// Persist and publish `CoreEvent::SettingsChanged`.
    async fn update(&self, settings: Settings) -> KResult<()>;
}
