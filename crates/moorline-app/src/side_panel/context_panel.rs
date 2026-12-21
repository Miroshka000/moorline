use gpui::{App, IntoElement, ParentElement, SharedString, Styled, Window, div, px};
use gpui_component::button::{Button, ButtonGroup};
use gpui_component::{ActiveTheme as _, Selectable as _, Sizable as _, v_flex};
use rust_i18n::t;

/// Width of the right panel.
const PANEL_WIDTH: f32 = 320.;

/// The panels of the right column, in switcher order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelKind {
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

/// The right column for the focused host: SFTP, ports, Docker, logs, snippets.
///
/// The panels themselves come from `moorline-ui-panels` (P10) and are created through their
/// public constructors in round 2; until then each switch position shows its empty state.
pub fn context_panel(
    kind: PanelKind,
    host_label: Option<String>,
    on_pick: impl Fn(PanelKind, &mut Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    let theme = cx.theme();
    let switcher = PanelKind::ALL
        .iter()
        .enumerate()
        .fold(
            ButtonGroup::new("context-panel-switch").small().outline(),
            |group, (index, choice)| {
                group.child(
                    Button::new(("context-panel-kind", index))
                        .label(choice.title())
                        .selected(*choice == kind),
                )
            },
        )
        .on_click(move |selected: &Vec<usize>, window, cx| {
            if let Some(kind) = selected
                .first()
                .and_then(|index| PanelKind::ALL.get(*index))
            {
                on_pick(*kind, window, cx);
            }
        });
    let subject = host_label.unwrap_or_else(|| t!("panels.no_host").into_owned());
    v_flex()
        .w(px(PANEL_WIDTH))
        .flex_none()
        .h_full()
        .border_l_1()
        .border_color(theme.border)
        .bg(theme.background)
        .child(div().p_2().child(switcher))
        .child(
            v_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .gap_1()
                .p_4()
                .text_sm()
                .child(SharedString::from(kind.title()))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(subject),
                ),
        )
}
