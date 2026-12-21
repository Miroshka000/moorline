//! The two ends a new forward joins, laid out as its row will show them: this computer on the
//! left, the server on the right, and the rope between them.

use super::form::{ForwardField, ForwardType};
use super::form_render::error;
use super::form_view::FormInputs;
use super::view::ForwardsPanel;
use crate::common::{field, muted};
use crate::look::{LineState, Rope, Towards, code_field, host_color};
use gpui::{
    Context, Div, Entity, FontWeight, InteractiveElement as _, ParentElement, Styled, div, px,
};
use gpui_component::input::InputState;
use gpui_component::{ActiveTheme, h_flex, v_flex};
use rust_i18n::t;

const PORT_WIDTH: f32 = 84.;
const ROPE_WIDTH: f32 = 64.;
/// From the top of an end to the middle of its fields: the rope lies there.
const ROPE_TOP: f32 = 50.;

impl ForwardsPanel {
    /// This computer on the left, the server on the right and the rope between them, pointing
    /// where the connections go.
    pub(super) fn render_ends(&self, form: &FormInputs, wide: bool, cx: &mut Context<Self>) -> Div {
        let (listens, target) = (listening_fields(form, cx), target_fields(form, cx));
        let (here, there, towards) = match form.kind {
            ForwardType::Local => (listens, target, Towards::End),
            ForwardType::Remote => (target, listens, Towards::Start),
            ForwardType::Dynamic => (listens, anywhere(cx), Towards::End),
        };
        let here = end(t!("forwards.here").into_owned(), here);
        let there = end(t!("forwards.there").into_owned(), there);
        if !wide {
            return v_flex().gap_3().child(here).child(there);
        }
        let chosen = form.host.read(cx).selected_value().copied();
        let host = self.hosts.iter().find(|host| Some(host.id) == chosen);
        let color = host.map_or(cx.theme().primary, |host| host_color(host, cx));
        let rope = div()
            .flex_none()
            .w(px(ROPE_WIDTH))
            .pt(px(ROPE_TOP))
            .child(Rope::new(color, LineState::Live, towards));
        h_flex()
            .gap_4()
            .items_start()
            .child(here.flex_1())
            .child(rope)
            .child(there.flex_1())
    }
}

/// One end of the forward: whose it is, and its fields.
fn end(title: String, fields: Div) -> Div {
    v_flex()
        .min_w_0()
        .gap_1p5()
        .child(div().font_weight(FontWeight::MEDIUM).child(title))
        .child(fields)
}

fn listening_fields(form: &FormInputs, cx: &Context<ForwardsPanel>) -> Div {
    let address = (
        "forwards.bind_addr",
        &form.bind_addr,
        ForwardField::BindAddr,
    );
    let port = (
        "forwards.bind_port",
        &form.bind_port,
        ForwardField::BindPort,
    );
    address_and_port(form, address, port, cx)
}

fn target_fields(form: &FormInputs, cx: &Context<ForwardsPanel>) -> Div {
    let address = (
        "forwards.target_host",
        &form.target_host,
        ForwardField::TargetHost,
    );
    let port = (
        "forwards.target_port",
        &form.target_port,
        ForwardField::TargetPort,
    );
    address_and_port(form, address, port, cx)
}

/// SOCKS has no address on the server's side to fill in.
fn anywhere(cx: &Context<ForwardsPanel>) -> Div {
    muted(t!("forwards.anywhere_hint").into_owned(), cx)
}

/// A field's caption key, its input and what the check calls it.
type Labelled<'a> = (&'static str, &'a Entity<InputState>, ForwardField);

fn address_and_port(
    form: &FormInputs,
    address: Labelled,
    port: Labelled,
    cx: &Context<ForwardsPanel>,
) -> Div {
    let labelled = |(caption, input, which): Labelled, problem: &str| {
        // Tests find the field by its caption key, e.g. `field-forwards.bind_port`.
        let control = div()
            .debug_selector(move || format!("field-{caption}"))
            .child(code_field(input, cx));
        let problem = error(form, which, problem);
        field(t!(caption).into_owned(), control, problem, cx)
    };
    h_flex()
        .gap_2()
        .items_start()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(labelled(address, "forwards.bad_address")),
        )
        .child(
            div()
                .flex_none()
                .w(px(PORT_WIDTH))
                .child(labelled(port, "forwards.bad_port")),
        )
}
