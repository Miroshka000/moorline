use super::PaletteEntry;
use crate::agent_modes::mode_label;
use crate::hosts::HostDirectory;
use crate::workspace::keys_text;
use gpui::{App, Hsla, IntoElement, ParentElement as _, SharedString, Styled as _, div, px};
use gpui_component::{ActiveTheme as _, h_flex};
use moorline_api::agent::AgentMode;
use moorline_ui_panels::look::{LineState, host_color, host_mark};

/// Width of the label's column, so the addresses of all hosts start at one line.
const LABEL_WIDTH: f32 = 168.;

/// What a palette row shows, read from the directory once per frame.
#[derive(Clone)]
pub struct PaletteRow {
    label: SharedString,
    detail: Option<SharedString>,
    /// The line of a host and whether agents work there without questions.
    host: Option<(Hsla, LineState, bool)>,
    keys: Option<SharedString>,
}

impl PaletteRow {
    pub fn of(entry: &PaletteEntry, directory: &HostDirectory, cx: &App) -> Self {
        let host = entry.host.and_then(|id| {
            let host = directory.host(id)?;
            let unasked = host.agent_mode == AgentMode::Bypass;
            Some((host_color(host, cx), directory.line(id), unasked))
        });
        Self {
            label: entry.label.clone().into(),
            detail: entry.detail.clone().map(SharedString::from),
            host,
            keys: keys_text(entry.action.as_ref()).map(SharedString::from),
        }
    }

    /// The row's content: the host's line, the label, the address or the snippet's first line,
    /// and at the end the keys of a command or a warning about agents.
    pub fn render(&self, cx: &App) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let label = div().flex_none().truncate().child(self.label.clone());
        let label = match self.detail {
            Some(_) => label.w(px(LABEL_WIDTH)),
            None => label,
        };
        let detail = self.detail.clone().map(|detail| {
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_xs()
                .font_family(theme.mono_font_family.clone())
                .text_color(theme.muted_foreground)
                .child(detail)
        });
        let unasked = self.host.is_some_and(|(.., unasked)| unasked).then(|| {
            div()
                .flex_none()
                .text_xs()
                .text_color(theme.warning)
                .child(mode_label(AgentMode::Bypass).to_lowercase())
        });
        let keys = self.keys.clone().map(|keys| {
            div()
                .flex_none()
                .ml_auto()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(keys)
        });
        h_flex()
            .w_full()
            .min_w_0()
            .gap_3()
            .children(self.host.map(|(color, state, _)| host_mark(color, state)))
            .child(label)
            .children(detail)
            .children(unasked)
            .children(keys)
    }
}
