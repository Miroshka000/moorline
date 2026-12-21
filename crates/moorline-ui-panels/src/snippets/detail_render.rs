//! Drawing the selected snippet: its variables, the command as it stands and what to do with it.

use super::command_text::command_text;
use super::view::SnippetsPanel;
use crate::common::{confirm_row, field, muted};
use crate::look::{IconName, SoftButton, code_field, icon_button, soft_scroll, text_button};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement, Styled,
    div, px,
};
use gpui_component::button::ButtonVariants as _;
use gpui_component::{ActiveTheme, h_flex, v_flex};
use moorline_api::ids::SnippetId;
use moorline_api::model::Snippet;
use rust_i18n::t;

/// The snippet does not grow wider than this.
const DETAIL_WIDTH: f32 = 640.;

impl SnippetsPanel {
    /// The selected snippet next to the list; nothing while none is selected.
    pub(super) fn render_detail(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(snippet) = self.selected().cloned() else {
            return div().into_any_element();
        };
        let whole = v_flex()
            .w_full()
            .max_w(px(DETAIL_WIDTH))
            .gap_3()
            .p_4()
            .child(
                div()
                    .text_base()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(snippet.name.clone()),
            )
            .child(self.render_selected(&snippet, cx));
        soft_scroll(v_flex().id("snippet-detail").size_full().child(whole)).into_any_element()
    }

    /// What it does, its variables, the command as it stands, and the buttons.
    pub(super) fn render_selected(&self, snippet: &Snippet, cx: &mut Context<Self>) -> Div {
        let tags = snippet.tags.join(", ");
        let about: Vec<&str> = [snippet.description.as_str(), tags.as_str()]
            .into_iter()
            .filter(|text| !text.is_empty())
            .collect();
        let about = about.join(" · ");
        let variables: Vec<Div> = (self.variables.iter())
            .map(|(name, input)| {
                let value = code_field(input, cx);
                field(name.clone(), value, None, cx)
            })
            .collect();
        v_flex()
            .w_full()
            .gap_3()
            .when(!about.is_empty(), |this| this.child(muted(about, cx)))
            .children(variables)
            .child(self.render_command(cx))
            .child(self.render_detail_actions(snippet.id, cx))
    }

    /// The command as it will be pasted: values where they are typed, names where they are not.
    fn render_command(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        div()
            .w_full()
            .p_2p5()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.background)
            .text_sm()
            .font_family(theme.mono_font_family.clone())
            .child(command_text(&self.preview(cx), cx))
    }

    fn render_detail_actions(&self, id: SnippetId, cx: &mut Context<Self>) -> AnyElement {
        if self.confirm_delete == Some(id) {
            return confirm_row(
                "snippet-delete",
                t!("snippets.confirm_delete").into_owned(),
                t!("common.delete").into_owned(),
                cx.listener(move |this, _, window, cx| this.delete(id, window, cx)),
                cx.listener(|this, _, _, cx| {
                    this.confirm_delete = None;
                    cx.notify();
                }),
            )
            .into_any_element();
        }
        h_flex()
            .gap_2()
            .child(
                text_button("snippet-paste", t!("snippets.paste").into_owned())
                    .primary()
                    .tooltip(t!("snippets.paste_hint").into_owned())
                    .on_click(cx.listener(|this, _, _, cx| this.paste(false, cx))),
            )
            .children(self.can_run().then(|| {
                text_button("snippet-run", t!("snippets.run").into_owned())
                    .tooltip(t!("snippets.run_hint").into_owned())
                    .on_click(cx.listener(|this, _, _, cx| this.paste(true, cx)))
            }))
            .child(div().flex_1())
            .children(self.render_manage_buttons(id, cx))
            .into_any_element()
    }

    /// Edit, pin (for a host) and delete: quieter than paste and run.
    fn render_manage_buttons(&self, id: SnippetId, cx: &mut Context<Self>) -> Vec<SoftButton> {
        let edit = icon_button(
            "snippet-edit",
            IconName::Pencil,
            t!("snippets.edit").into_owned(),
        )
        .on_click(cx.listener(move |this, _, window, cx| this.open_editor(Some(id), window, cx)));
        let (icon, tip) = if self.is_pinned(id) {
            (IconName::PinOff, t!("snippets.unpin"))
        } else {
            (IconName::Pin, t!("snippets.pin"))
        };
        let pin = self.host.is_some().then(|| {
            icon_button("snippet-pin", icon, tip.into_owned())
                .on_click(cx.listener(move |this, _, window, cx| this.toggle_pin(id, window, cx)))
        });
        let delete = icon_button(
            "snippet-delete",
            IconName::Trash,
            t!("common.delete").into_owned(),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.confirm_delete = Some(id);
            cx.notify();
        }));
        [edit].into_iter().chain(pin).chain([delete]).collect()
    }
}
