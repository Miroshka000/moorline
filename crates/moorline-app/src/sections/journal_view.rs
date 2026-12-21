use crate::hosts::HostDirectory;
use crate::settings_ui::AuditView;
use gpui::{
    AppContext as _, Context, Entity, FocusHandle, Focusable, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Render, StatefulInteractiveElement, Styled, Window, div,
};
use gpui_component::{ActiveTheme as _, v_flex};
use rust_i18n::t;

/// The journal page: the same audit view as Settings → Agents (agent calls, the user's
/// permission changes, the chain check), on a whole tab.
pub struct JournalView {
    audit: Entity<AuditView>,
    focus: FocusHandle,
}

impl Focusable for JournalView {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl JournalView {
    /// The journal; `directory` names the hosts of each record.
    pub fn new(directory: Entity<HostDirectory>, cx: &mut Context<Self>) -> Self {
        Self {
            audit: cx.new(|cx| AuditView::new(directory, cx)),
            focus: cx.focus_handle(),
        }
    }
}

impl Render for JournalView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        v_flex()
            .id("journal")
            .track_focus(&self.focus)
            .size_full()
            .bg(theme.background)
            .child(
                div()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(theme.border)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t!("sections.journal").into_owned()),
            )
            .child(
                div()
                    .id("journal-entries")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_3()
                    .child(self.audit.clone()),
            )
    }
}
