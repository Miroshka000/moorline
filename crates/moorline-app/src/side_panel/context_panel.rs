use gpui::{AnyView, Entity, Pixels, Subscription, px};
use moorline_api::ids::HostId;
use moorline_ui_panels::SftpPanel;
use moorline_ui_panels::look::Leaving;
use rust_i18n::t;
use std::time::Instant;

/// Width of the right column until the user drags its edge.
const DEFAULT_WIDTH: Pixels = px(400.);

/// The panels of the right column, in the order of the host bar.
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
    /// Every panel in the order of the host bar.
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

    /// The panel's name on the host bar.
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
pub struct ContextPanel {
    /// The column is shown (Ctrl/Cmd+Shift+R, or its name on the host bar).
    pub open: bool,
    /// The page it shows.
    pub kind: PanelKind,
    /// The width the user gave it; a narrow window shows less.
    pub width: Pixels,
    /// How many times it was opened: each time it slides in.
    pub openings: usize,
    pub built: Option<BuiltPanel>,
    /// The panel of the column that was just closed, while it slides out.
    pub leaving: Option<Leaving<AnyView>>,
}

impl Default for ContextPanel {
    fn default() -> Self {
        Self {
            open: false,
            kind: PanelKind::default(),
            width: DEFAULT_WIDTH,
            openings: 0,
            built: None,
            leaving: None,
        }
    }
}

impl ContextPanel {
    /// Opens the column on `kind`; a click on the page that is open closes it.
    pub fn pick(&mut self, kind: PanelKind, now: Instant) {
        if self.open && self.kind == kind {
            return self.close(now);
        }
        self.kind = kind;
        self.show();
    }

    /// Shows the column if it is hidden, hides it otherwise.
    pub fn toggle(&mut self, now: Instant) {
        if self.open {
            self.close(now);
        } else {
            self.show();
        }
    }

    fn show(&mut self) {
        if !self.open {
            self.open = true;
            self.openings += 1;
            self.leaving = None;
        }
    }

    /// Hides the column; its panel is dropped once it has slid out.
    fn close(&mut self, now: Instant) {
        self.open = false;
        let panel = self.built.take();
        self.leaving = panel.map(|panel| Leaving::new(panel.view, now));
    }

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_opens_its_page_and_closes_it_again() {
        let (mut panel, now) = (ContextPanel::default(), Instant::now());
        panel.pick(PanelKind::Docker, now);
        assert!(panel.open && panel.kind == PanelKind::Docker);
        panel.pick(PanelKind::Logs, now);
        assert!(panel.open && panel.kind == PanelKind::Logs);
        assert_eq!(panel.openings, 1, "another page does not slide in again");
        panel.pick(PanelKind::Logs, now);
        assert!(!panel.open);
        panel.toggle(now);
        assert!(panel.open && panel.kind == PanelKind::Logs);
        assert_eq!(panel.openings, 2);
    }
}
