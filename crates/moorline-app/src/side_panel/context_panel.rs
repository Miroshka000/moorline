use gpui::{AnyView, Entity, Subscription};
use moorline_api::ids::HostId;
use moorline_ui_panels::SftpPanel;
use rust_i18n::t;

/// The panels of the right column, in switcher order.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PanelKind {
    #[default]
    Sftp,
    Ports,
    Docker,
    Logs,
    Snippets,
}

impl PanelKind {
    /// Every panel in switcher order.
    pub const ALL: [PanelKind; 5] = [
        PanelKind::Sftp,
        PanelKind::Ports,
        PanelKind::Docker,
        PanelKind::Logs,
        PanelKind::Snippets,
    ];

    /// A name for element ids and test selectors (`panel-ports`).
    pub fn key(self) -> &'static str {
        match self {
            Self::Sftp => "sftp",
            Self::Ports => "ports",
            Self::Docker => "docker",
            Self::Logs => "logs",
            Self::Snippets => "snippets",
        }
    }

    /// The panel's name on the switcher.
    pub fn title(self) -> String {
        match self {
            Self::Sftp => t!("panels.sftp"),
            Self::Ports => t!("panels.ports"),
            Self::Docker => t!("panels.docker"),
            Self::Logs => t!("panels.logs"),
            Self::Snippets => t!("panels.snippets"),
        }
        .into_owned()
    }
}

/// A panel built for one host.
pub struct BuiltPanel {
    pub host: HostId,
    pub kind: PanelKind,
    pub view: AnyView,
    /// The SFTP panel, which follows the folder of the host's terminal (OSC 7).
    pub sftp: Option<Entity<SftpPanel>>,
    /// The panel's events (snippets to paste); dropped with the panel.
    pub _subscription: Option<Subscription>,
}

/// The right column of terminal tabs: SFTP, ports, Docker, logs and snippets of the focused
/// host. The panel is built when the column is open and rebuilt when the host or the page
/// changes, so a hidden column costs nothing.
#[derive(Default)]
pub struct ContextPanel {
    /// The column is shown (Ctrl/Cmd+Shift+R).
    pub open: bool,
    /// The page the switcher shows.
    pub kind: PanelKind,
    pub built: Option<BuiltPanel>,
}

impl ContextPanel {
    /// Whether the built panel is the one for `host` and the current page.
    pub fn is_built_for(&self, host: HostId) -> bool {
        self.built
            .as_ref()
            .is_some_and(|built| built.host == host && built.kind == self.kind)
    }

    /// The SFTP panel when it shows `host`.
    pub fn sftp_of(&self, host: HostId) -> Option<&Entity<SftpPanel>> {
        self.built
            .as_ref()
            .filter(|built| built.host == host)
            .and_then(|built| built.sftp.as_ref())
    }
}
