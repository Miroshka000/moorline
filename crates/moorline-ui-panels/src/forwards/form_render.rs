//! Drawing the "new forward" form.

use super::form::{ForwardField, ForwardType};
use super::form_view::FormInputs;
use super::view::ForwardsPanel;
use crate::common::{field, small_button};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    Context, Div, Entity, InteractiveElement as _, IntoElement, ParentElement, SharedString,
    Styled, div, px,
};
use gpui_component::button::{Button, ButtonGroup, ButtonVariants as _};
use gpui_component::input::{Input, InputState};
use gpui_component::select::Select;
use gpui_component::switch::Switch;
use gpui_component::{ActiveTheme, Selectable as _, Sizable as _, h_flex, v_flex};
use rust_i18n::t;

/// Width of the port fields.
const PORT_WIDTH: f32 = 110.;
const HOST_WIDTH: f32 = 260.;

impl ForwardsPanel {
    pub(super) fn render_form(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let form = self.form.as_ref()?;
        Some(
            v_flex()
                .gap_3()
                .px_3()
                .py_3()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(self.render_host_and_kind(form, cx))
                .child(render_addresses(form, cx))
                .child(field(
                    t!("forwards.label").into_owned(),
                    small_input(&form.label),
                    None,
                    cx,
                ))
                .child(self.render_form_switches(form, cx))
                .child(self.render_form_buttons(cx)),
        )
    }

    fn render_host_and_kind(&self, form: &FormInputs, cx: &mut Context<Self>) -> Div {
        let kinds = ButtonGroup::new("forward-kind")
            .small()
            .children(ForwardType::ALL.iter().map(|kind| {
                Button::new(SharedString::from(format!("forward-kind-{kind:?}")))
                    .label(kind_label(*kind))
                    .selected(form.kind == *kind)
            }))
            .on_click(cx.listener(|this, clicked: &Vec<usize>, _, cx| {
                if let (Some(form), Some(index)) = (this.form.as_mut(), clicked.first()) {
                    form.kind = ForwardType::ALL[*index];
                    cx.notify();
                }
            }));
        let host = field(
            t!("forwards.host").into_owned(),
            Select::new(&form.host).small(),
            error(form, ForwardField::Host, "forwards.host_missing"),
            cx,
        );
        h_flex()
            .gap_3()
            .child(div().w(px(HOST_WIDTH)).child(host))
            .child(field(t!("forwards.kind").into_owned(), kinds, None, cx))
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
            .gap_4()
            .child(save)
            .when(form.save, |this| this.child(auto_start))
    }

    fn render_form_buttons(&self, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .gap_2()
            .child(
                small_button("forward-submit", t!("forwards.submit").into_owned())
                    .primary()
                    .debug_selector(|| "forward-submit".into())
                    .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
            )
            .child(
                small_button("forward-cancel", t!("common.cancel").into_owned())
                    .ghost()
                    .on_click(cx.listener(|this, _, window, cx| this.close_form(window, cx))),
            )
    }
}

/// Listen address and port; target host and port for `-L` and `-R`.
fn render_addresses(form: &FormInputs, cx: &mut Context<ForwardsPanel>) -> Div {
    let listen = [
        (
            "forwards.bind_addr",
            &form.bind_addr,
            ForwardField::BindAddr,
        ),
        (
            "forwards.bind_port",
            &form.bind_port,
            ForwardField::BindPort,
        ),
    ];
    let target = [
        (
            "forwards.target_host",
            &form.target_host,
            ForwardField::TargetHost,
        ),
        (
            "forwards.target_port",
            &form.target_port,
            ForwardField::TargetPort,
        ),
    ];
    let shown = if form.kind.needs_target() {
        &[listen, target][..]
    } else {
        &[listen][..]
    };
    let fields: Vec<Div> = (shown.iter().flatten())
        .map(|(caption, input, which)| address_field(form, caption, input, *which, cx))
        .collect();
    h_flex().gap_3().items_start().children(fields)
}

/// One field of [`render_addresses`]: a port is narrow, a host name takes the rest.
fn address_field(
    form: &FormInputs,
    caption: &str,
    input: &Entity<InputState>,
    which: ForwardField,
    cx: &mut Context<ForwardsPanel>,
) -> Div {
    let port = matches!(which, ForwardField::BindPort | ForwardField::TargetPort);
    let (slot, problem) = if port {
        (div().w(px(PORT_WIDTH)), "forwards.bad_port")
    } else {
        (div().flex_1(), "forwards.bad_address")
    };
    // Tests find the field by its caption key, e.g. `field-forwards.bind_port`.
    let selector = format!("field-{caption}");
    let control = div()
        .debug_selector(move || selector)
        .child(small_input(input));
    slot.child(field(
        t!(caption).into_owned(),
        control,
        error(form, which, problem),
        cx,
    ))
}

fn small_input(input: &Entity<InputState>) -> Input {
    Input::new(input).small()
}

/// The message under `which` if the last check found it wrong.
fn error(form: &FormInputs, which: ForwardField, key: &str) -> Option<SharedString> {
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
