use super::TabInfo;
use super::tab_widths::{TAB_GAP, TAB_START};
use gpui::{App, Div, Hsla, ParentElement as _, SharedString, Styled as _, div};
use gpui_component::{ActiveTheme as _, h_flex};
use moorline_ui_panels::look::{LineState, host_mark};
use std::time::{Duration, Instant};

/// Its place is folded up long before this.
const FOLDED_AFTER: Duration = Duration::from_millis(900);

/// A tab that was just closed: its place folds up, so the tabs after it glide together.
pub struct ClosingTab {
    /// Its place among the tabs that stayed.
    pub index: usize,
    /// The number it had as a tab, for its room in the strip.
    pub id: u64,
    title: SharedString,
    line: Option<(Hsla, LineState)>,
    since: Instant,
}

impl ClosingTab {
    /// The tab `id` that was at `index` until `now`.
    pub fn new(index: usize, id: u64, info: TabInfo, now: Instant) -> Self {
        Self {
            index,
            id,
            title: info.title.into(),
            line: info.line,
            since: now,
        }
    }

    /// Nothing of it can be seen any more.
    pub fn is_gone(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.since) >= FOLDED_AFTER
    }

    /// What it leaves behind while its place folds up. It cannot be clicked any more.
    pub(super) fn render(&self, cx: &App) -> Div {
        h_flex()
            .flex_none()
            .gap(TAB_GAP)
            .pl(TAB_START)
            .text_color(cx.theme().muted_foreground)
            .children(self.line.map(|(color, state)| host_mark(color, state)))
            .child(div().whitespace_nowrap().child(self.title.clone()))
    }
}
