//! The "delete host" row at the end of the host editor, with its confirmation.

use super::view::HostEditor;
use crate::common::{confirm_row, small_button};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled};
use gpui_component::button::ButtonVariants as _;
use gpui_component::{ActiveTheme, h_flex};
use rust_i18n::t;

impl HostEditor {
    /// "Delete host" for a saved host, or the question after it.
    pub(super) fn render_delete(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.is_new || self.base.is_none() {
            return None;
        }
        let content = if self.confirm_delete {
            confirm_row(
                "host-delete",
                t!("hosts.confirm_delete").into_owned(),
                t!("common.delete").into_owned(),
                cx.listener(|this, _, _, cx| this.delete(cx)),
                cx.listener(|this, _, _, cx| {
                    this.confirm_delete = false;
                    cx.notify();
                }),
            )
            .into_any_element()
        } else {
            small_button("host-delete", t!("hosts.delete").into_owned())
                .ghost()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.confirm_delete = true;
                    cx.notify();
                }))
                .into_any_element()
        };
        Some(
            h_flex()
                .pt_4()
                .border_t_1()
                .border_color(cx.theme().border)
                .child(content)
                .into_any_element(),
        )
    }
}
