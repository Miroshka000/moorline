use gpui_kit_assets::IconName;
use rust_i18n::t;

/// A page of the left column, opened as a workspace tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Section {
    /// Two file panes: this computer and a host (`SftpPanel`).
    Sftp,
    /// Keys and passwords of the vault (`KeyManager`).
    Keys,
    /// Port forwards of every host (`ForwardsPanel`).
    Forwards,
    /// Snippets of every host (`SnippetsPanel`).
    Snippets,
    /// Trusted host keys (`KnownHostsPanel`).
    KnownHosts,
    /// The agent audit journal with the chain check.
    Journal,
}

impl Section {
    /// Every section in column order.
    pub const ALL: [Section; 6] = [
        Section::Sftp,
        Section::Keys,
        Section::Forwards,
        Section::Snippets,
        Section::KnownHosts,
        Section::Journal,
    ];

    /// The section's name in the column, on its tab and in the palette.
    pub fn title(self) -> String {
        match self {
            Self::Sftp => t!("sections.sftp"),
            Self::Keys => t!("sections.keys"),
            Self::Forwards => t!("sections.forwards"),
            Self::Snippets => t!("sections.snippets"),
            Self::KnownHosts => t!("sections.known_hosts"),
            Self::Journal => t!("sections.journal"),
        }
        .into_owned()
    }

    /// The section's icon in the column.
    pub fn icon(self) -> IconName {
        match self {
            Self::Sftp => IconName::Folders,
            Self::Keys => IconName::KeyRound,
            Self::Forwards => IconName::ArrowLeftRight,
            Self::Snippets => IconName::CodeXml,
            Self::KnownHosts => IconName::ShieldCheck,
            Self::Journal => IconName::ScrollText,
        }
    }

    /// A name for element ids and test selectors (`section-sftp`).
    pub fn key(self) -> &'static str {
        match self {
            Self::Sftp => "sftp",
            Self::Keys => "keys",
            Self::Forwards => "forwards",
            Self::Snippets => "snippets",
            Self::KnownHosts => "known-hosts",
            Self::Journal => "journal",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_section_has_its_own_key_and_title() {
        let keys: HashSet<_> = Section::ALL.iter().map(|s| s.key()).collect();
        let titles: HashSet<_> = Section::ALL.iter().map(|s| s.title()).collect();
        assert_eq!(keys.len(), Section::ALL.len());
        assert_eq!(titles.len(), Section::ALL.len());
    }
}
