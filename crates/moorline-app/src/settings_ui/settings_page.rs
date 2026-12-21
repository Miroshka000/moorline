use rust_i18n::t;

/// A page of the settings tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsPage {
    /// Theme, accent, density, language, fonts.
    Look,
    /// Files at once and connections per host.
    Transfers,
    /// What agents may do. Shown while the vault is open.
    Agents,
    /// Locking and the master password.
    Vault,
}

impl SettingsPage {
    /// Every page, in the order the bar names them.
    pub const ALL: [SettingsPage; 4] = [Self::Look, Self::Transfers, Self::Agents, Self::Vault];

    /// The page's name in the bar.
    pub fn title(self) -> String {
        match self {
            Self::Look => t!("settings.appearance"),
            Self::Transfers => t!("settings.transfers"),
            Self::Agents => t!("settings.agents"),
            Self::Vault => t!("settings.vault"),
        }
        .into_owned()
    }

    /// A name for its element id and test selector.
    pub fn key(self) -> &'static str {
        match self {
            Self::Look => "settings-look",
            Self::Transfers => "settings-transfers",
            Self::Agents => "settings-agents",
            Self::Vault => "settings-vault",
        }
    }
}
