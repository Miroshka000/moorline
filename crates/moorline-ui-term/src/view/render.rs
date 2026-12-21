//! The view's element tree: the grid with its input handlers, and what floats over it (search,
//! TUI buttons, link preview, shell state, questions).

use super::TerminalView;
use crate::actions::{TERMINAL_CONTEXT, TERMINAL_VIEW_CONTEXT};
use crate::render::{TermPalette, TerminalElement};
use gpui::Div;
use gpui::{
    AnyElement, Context, ExternalPaths, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Render, Stateful, Styled, Window, div,
};
use gpui_component::{ActiveTheme, h_flex};
use rust_i18n::t;

impl Render for TerminalView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .key_context(TERMINAL_VIEW_CONTEXT)
            .on_action(cx.listener(Self::confirm_prompt))
            .on_action(cx.listener(Self::dismiss_prompt))
            .relative()
            .size_full()
            .child(self.render_grid(cx))
            .children(self.render_search(cx))
            .children(self.render_tui_bar(cx))
            .children(self.render_link_preview(cx))
            .children(self.render_state(cx))
            .children(self.render_prompt(cx))
    }
}

impl TerminalView {
    /// The focusable grid: keys, actions, mouse, wheel and file drops land here.
    fn render_grid(&mut self, cx: &mut Context<Self>) -> Stateful<Div> {
        let palette = TermPalette::from_theme(cx.theme());
        div()
            .id("terminal-grid")
            .key_context(TERMINAL_CONTEXT)
            .track_focus(&self.focus_handle)
            .size_full()
            .bg(palette.background)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::find))
            .on_action(cx.listener(Self::scroll_line_up))
            .on_action(cx.listener(Self::scroll_line_down))
            .on_action(cx.listener(Self::scroll_page_up))
            .on_action(cx.listener(Self::scroll_page_down))
            .on_action(cx.listener(Self::scroll_to_top))
            .on_action(cx.listener(Self::scroll_to_bottom))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::on_mouse_down))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up(MouseButton::Right, cx.listener(Self::on_mouse_up))
            .on_mouse_up(MouseButton::Middle, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_scroll(cx.listener(Self::on_scroll))
            .on_modifiers_changed(cx.listener(Self::on_modifiers_changed))
            .drag_over::<ExternalPaths>(move |style, _, _, _| style.bg(palette.drop_target))
            .on_drop(cx.listener(Self::on_drop_files))
            .child(TerminalElement::new(cx.entity(), self.focus_handle.clone()))
    }

    /// Where the hovered link goes, before it is clicked.
    fn render_link_preview(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let link = self.pointer.hovered_link.as_ref()?;
        if self.prompt.is_some() {
            return None;
        }
        let theme = cx.theme();
        let hint = if cfg!(target_os = "macos") {
            t!("link.hint_mac")
        } else {
            t!("link.hint")
        };
        let target = div()
            .font_family(theme.mono_font_family.clone())
            .child(link.target.display());
        let hint = div()
            .text_color(theme.muted_foreground)
            .child(hint.to_string());
        Some(
            h_flex()
                .absolute()
                .left_2()
                .bottom_2()
                .max_w_3_4()
                .gap_2()
                .px_2()
                .py_1()
                .text_xs()
                .bg(theme.popover)
                .text_color(theme.popover_foreground)
                .border_1()
                .border_color(theme.border)
                .rounded(theme.radius)
                .child(target)
                .child(hint)
                .into_any_element(),
        )
    }
}
