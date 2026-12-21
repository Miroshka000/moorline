//! Drawing the panes of a tab, each terminal with its host's line along its side.

use super::{PaneContent, TabInfo, Workspace, WorkspaceTab};
use crate::layout::PaneId;
use crate::motion::moored_share;
use gpui::{
    AnyElement, Context, Div, Entity, InteractiveElement as _, IntoElement as _, MouseButton,
    ParentElement as _, Styled as _, Window, div,
};
use gpui_component::{ActiveTheme as _, h_flex, v_flex};
use moorline_ui_panels::look::{HostLine, LineState};
use moorline_ui_term::TerminalView;

impl Workspace {
    /// The panes of `tab`.
    pub(super) fn render_grid(
        &self,
        tab: &WorkspaceTab,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let focused = tab.grid.focused();
        let columns: Vec<_> = tab
            .grid
            .columns()
            .iter()
            .map(|column| {
                let panes = column.iter().filter_map(|pane| {
                    let content = tab.panes.get(pane)?;
                    Some(self.render_pane(*pane, content, focused == *pane, window, cx))
                });
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .gap_px()
                    .children(panes.collect::<Vec<_>>())
            })
            .collect();
        // The hairlines between panes are what shows through the gaps.
        h_flex()
            .size_full()
            .gap_px()
            .bg(cx.theme().border)
            .children(columns)
    }

    /// One pane of the grid; a click in it makes it the focused one. A terminal has its host's
    /// line along its side, pale while another pane has the keyboard.
    fn render_pane(
        &self,
        pane: PaneId,
        content: &PaneContent,
        focused: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let line = content
            .terminal()
            .and_then(|terminal| self.mooring_line(terminal, focused, window, cx));
        h_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .items_stretch()
            .overflow_hidden()
            .bg(cx.theme().background)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| this.focus_pane(pane, window, cx)),
            )
            .children(line)
            .child(div().flex_1().min_w_0().h_full().child(content.view()))
            .into_any_element()
    }

    /// The line along a terminal. When its shell comes up the line is drawn from top to bottom.
    fn mooring_line(
        &self,
        terminal: &Entity<TerminalView>,
        focused: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> Option<HostLine> {
        let info = TabInfo::of_terminal(terminal, self.directory.read(cx), cx);
        let (color, state) = info.line?;
        let line = HostLine::side(color, state);
        if !focused {
            return Some(line.drawn(0.));
        }
        let since = self.moored.get(&terminal.entity_id());
        let now = cx.background_executor().now();
        let share = since
            .filter(|_| state == LineState::Live && !cx.reduce_motion())
            .and_then(|since| moored_share(now.saturating_duration_since(*since)));
        Some(match share {
            Some(share) => {
                window.request_animation_frame();
                line.drawn(share)
            }
            None => line,
        })
    }
}
