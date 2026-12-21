use super::{PaneContent, WORKSPACE_CONTEXT, Workspace, render_status_line, render_tab_strip};
use crate::layout::PaneId;
use crate::palette::CommandPalette;
use gpui::{
    AnyElement, Context, Entity, InteractiveElement, IntoElement, MouseButton, ParentElement,
    Render, Styled, Window, deferred, div, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::{ActiveTheme as _, h_flex, v_flex};
use rust_i18n::t;

/// Distance of the palette from the top of the window.
const PALETTE_TOP: f32 = 64.;

impl Workspace {
    fn render_panes(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(tab) = self.tabs.active() else {
            return self.render_empty(cx);
        };
        // The focus ring only tells panes apart when there are several.
        let ringed = (tab.grid.len() > 1).then(|| tab.grid.focused());
        let columns: Vec<_> = tab
            .grid
            .columns()
            .iter()
            .map(|column| {
                let panes = column.iter().filter_map(|pane| {
                    let content = tab.panes.get(pane)?;
                    Some(self.render_pane(*pane, content, ringed == Some(*pane), cx))
                });
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .gap_px()
                    .children(panes.collect::<Vec<_>>())
            })
            .collect();
        h_flex()
            .flex_1()
            .min_h_0()
            .size_full()
            .gap_px()
            .children(columns)
            .into_any_element()
    }

    /// One pane of the grid; a click in it makes it the focused one.
    fn render_pane(
        &self,
        pane: PaneId,
        content: &PaneContent,
        ringed: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let border = if ringed { theme.ring } else { theme.border };
        div()
            .flex_1()
            .min_h_0()
            .overflow_hidden()
            .border_1()
            .border_color(border)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| this.focus_pane(pane, window, cx)),
            )
            .child(content.view())
            .into_any_element()
    }

    /// No tabs: one button, "New host" while there are none, "Connect" after.
    fn render_empty(&self, cx: &mut Context<Self>) -> AnyElement {
        let no_hosts = self.directory.read(cx).hosts().is_empty();
        let button = if no_hosts {
            Button::new("workspace-new-host")
                .label(t!("workspace.new_host").into_owned())
                .on_click(
                    cx.listener(|this, _, window, cx| this.open_host_editor(None, window, cx)),
                )
        } else {
            Button::new("workspace-quick-connect")
                .label(t!("workspace.quick_connect").into_owned())
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_palette(crate::palette::PaletteScope::Hosts, window, cx);
                }))
        };
        let theme = cx.theme();
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap_2()
            .text_color(theme.muted_foreground)
            .child(t!("workspace.empty").into_owned())
            .child(button.primary())
            .into_any_element()
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_columns(window, cx);
        let theme = cx.theme();
        let (background, foreground) = (theme.background, theme.foreground);
        let palette = self.palette.clone();
        let center = v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(render_tab_strip(self, cx))
            .child(self.render_panes(cx));
        let main = h_flex()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(self.sidebar.clone())
            .child(center)
            .children(self.render_context_panel(cx));
        let actions = self.bind_actions(
            v_flex()
                .id("workspace")
                .key_context(WORKSPACE_CONTEXT)
                .track_focus(&self.focus)
                .size_full()
                .bg(background)
                .text_color(foreground),
            cx,
        );
        actions
            .child(main)
            .child(self.feed.clone())
            .child(render_status_line(self, cx))
            .children(palette.map(palette_overlay))
    }
}

/// The palette floating over the top of the window.
fn palette_overlay(palette: Entity<CommandPalette>) -> impl IntoElement {
    deferred(
        div()
            .absolute()
            .top(px(PALETTE_TOP))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .child(palette),
    )
    .with_priority(1)
}
