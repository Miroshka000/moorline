use super::{Outbound, TerminalModel};
use serde::{Deserialize, Serialize};

/// Contextual buttons for full-screen TUI apps. Profiles are TOML files
/// (`profiles/tui/*.toml`, user dir overrides built-ins). Parsed by `moorline-term`,
/// rendered as an overlay bar by `moorline-ui-term`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TuiProfile {
    pub name: String,
    pub matcher: TuiMatcher,
    pub buttons: Vec<TuiButton>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TuiMatcher {
    /// Regex on the command that started the alt screen (from OSC 133 / shell integration).
    pub command: Option<String>,
    /// Regex on the window title.
    pub title: Option<String>,
    #[serde(default = "yes")]
    pub alt_screen_only: bool,
}
fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TuiButton {
    pub label: String,
    /// Key chord in `C-o`, `M-x`, `Esc :wq Enter` notation; parsed by `moorline-term`.
    pub keys: String,
    pub icon: Option<String>,
    /// Shown in a secondary "more" menu instead of the bar.
    #[serde(default)]
    pub secondary: bool,
}

/// Matches a profile and turns a button's `keys` into bytes for the current model state.
pub trait TuiProfiles: Send + Sync {
    fn active_profile(
        &self,
        command: Option<&str>,
        title: &str,
        alt_screen: bool,
    ) -> Option<TuiProfile>;
    fn encode_button(
        &self,
        model: &dyn TerminalModel,
        button: &TuiButton,
    ) -> crate::KResult<Outbound>;
    /// User profile files that were skipped when the profiles were read, as
    /// "<file>: <what is wrong>", for the settings screen.
    fn problems(&self) -> Vec<String> {
        Vec::new()
    }
}
