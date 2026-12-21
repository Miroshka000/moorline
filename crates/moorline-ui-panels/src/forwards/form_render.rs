//! Drawing the "new forward" form: which host and kind, its ends, its name and the switches.

use super::form::{ForwardField, ForwardType};
use super::form_view::FormInputs;
use super::view::ForwardsPanel;
use crate::common::field;
use crate::look::{segments, select_field, text_button, text_field};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    Context, Div, InteractiveElement as _, IntoElement, ParentElement, SharedString, Styled, div,
    px,
};
use gpui_component::button::ButtonVariants as _;
use gpui_component::switch::Switch;
use gpui_component::{ActiveTheme, h_flex, v_flex};
use rust_i18n::t;

/// The form does not grow wider than this.
const FORM_WIDTH: f32 = 680.;
const HOST_WIDTH: f32 = 240.;

impl ForwardsPanel {
    /// The form takes the place of the bar; `wide` puts the ends side by side.
    pub(super) fn render_form(
        &self,
        form: &FormInputs,
        wide: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let label = field(
            t!("forwards.label").into_owned(),
            text_field(&form.label),
            None,
            cx,
        );
        div()
            .flex_none()
            .w_full()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                v_flex()
                    .w_full()
                    .max_w(px(FORM_WIDTH))
                    .gap_4()
                    .px_3()
                    .py_3()
                    .child(self.render_host_and_kind(form, cx))
                    .child(self.render_ends(form, wide, cx))
                    .child(div().max_w(px(HOST_WIDTH)).child(label))
                    .child(self.render_form_switches(form, cx))
                    .child(self.render_form_buttons(form, cx)),
            )
    }

    fn render_host_and_kind(&self, form: &FormInputs, cx: &mut Context<Self>) -> Div {
        let panel = cx.weak_entity();
        let kinds = segments(
            "forward-kind",
            ForwardType::ALL.map(|kind| (kind, kind_label(kind))),
            form.kind,
            move |kind, _, cx| {
                let _closed = panel.update(cx, |panel, cx| {
                    if let Some(form) = panel.form.as_mut() {
                        form.kind = kind;
                        cx.notify();
                    }
                });
            },
        );
        let host = field(
            t!("forwards.host").into_owned(),
            select_field(&form.host),
            error(form, ForwardField::Host, "forwards.host_missing"),
            cx,
        );
        h_flex()
            .gap_3()
            .flex_wrap()
            .items_start()
            .child(div().w(px(HOST_WIDTH)).child(host))
            .child(div().child(field(t!("forwards.kind").into_owned(), kinds, None, cx)))
    }

    fn render_form_switches(&self, form: &FormInputs, cx: &mut Context<Self>) -> impl IntoElement {
        let save = Switch::new("forward-save")
            .checked(form.save)
            .label(t!("forwards.save").into_owned())
            .on_click(cx.listener(|this, checked: &bool, _, cx| {
                if let Some(form) = this.form.as_mut() {
                    form.save = *checked;
                    cx.notify();
                }
            }));
        let auto_start = Switch::new("forward-auto-start")
            .checked(form.auto_start)
            .label(t!("forwards.auto_start").into_owned())
            .on_click(cx.listener(|this, checked: &bool, _, cx| {
                if let Some(form) = this.form.as_mut() {
                    form.auto_start = *checked;
                    cx.notify();
                }
            }));
        h_flex()
            .gap_5()
            .flex_wrap()
            .child(save)
            .when(form.save, |this| this.child(auto_start))
    }

    fn render_form_buttons(&self, form: &FormInputs, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .gap_2()
            .child(
                text_button("forward-submit", t!("forwards.submit").into_owned())
                    .primary()
                    .loading(form.submitting)
                    .debug_selector(|| "forward-submit".into())
                    .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
            )
            .child(
                text_button("forward-cancel", t!("common.cancel").into_owned())
                    .ghost()
                    .on_click(cx.listener(|this, _, window, cx| this.close_form(window, cx))),
            )
    }
}

/// The message under `which` if the last check found it wrong.
pub(super) fn error(form: &FormInputs, which: ForwardField, key: &str) -> Option<SharedString> {
    form.errors
        .contains(&which)
        .then(|| SharedString::from(t!(key).into_owned()))
}

fn kind_label(kind: ForwardType) -> String {
    match kind {
        ForwardType::Local => t!("forwards.local"),
        ForwardType::Remote => t!("forwards.remote"),
        ForwardType::Dynamic => t!("forwards.dynamic"),
    }
    .into_owned()
}
