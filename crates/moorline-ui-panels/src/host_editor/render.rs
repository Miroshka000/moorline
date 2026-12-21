//! Drawing the host editor: one scrolling form in sections.

use super::problems::{self, Spot};
use super::view::{HostEditor, HostEditorEvent};
use crate::common::{confirm_row, field, header, muted, render_notice, section, small_button};
use gpui::{
    AnyElement, Context, Div, Entity, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::button::ButtonVariants as _;
use gpui_component::input::{Input, InputState, Textarea};
use gpui_component::select::Select;
use gpui_component::{ActiveTheme, Sizable as _, h_flex, v_flex};
use rust_i18n::t;

/// The form does not grow wider than this: long lines are hard to read.
const FORM_MAX_WIDTH: f32 = 680.;
/// Width of port, keepalive and color fields.
pub(super) const NARROW_FIELD: f32 = 100.;
const MEDIUM_FIELD: f32 = 200.;

impl Render for HostEditor {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = v_flex()
            .id("host-editor")
            .size_full()
            .bg(cx.theme().background);
        let form = v_flex()
            .w_full()
            .max_w(px(FORM_MAX_WIDTH))
            .gap_5()
            .p_4()
            .child(self.render_main(cx))
            .child(self.render_login(cx))
            .child(self.render_jumps(cx))
            .child(self.render_proxy(cx))
            .child(self.render_connection(cx))
            .child(self.render_agent(cx))
            .child(self.render_look(cx))
            .children(self.render_delete(cx));
        self.wire_actions(root, cx)
            .child(self.render_header(cx))
            .children(render_notice(&self.notice, cx))
            .child(
                div()
                    .id("host-form")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(form),
            )
    }
}

impl HostEditor {
    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let title = match &self.base {
            Some(host) if !self.is_new => t!("hosts.edit_title", host = host.label).into_owned(),
            _ => t!("hosts.new_title").into_owned(),
        };
        let save = small_button("host-save", t!("common.save").into_owned())
            .primary()
            .debug_selector(|| "host-save".into())
            .loading(self.saving)
            .tooltip(t!("common.save_hint").into_owned())
            .on_click(cx.listener(|this, _, window, cx| this.save(window, cx)));
        let close = small_button("host-close", t!("common.close").into_owned())
            .ghost()
            .on_click(cx.listener(|_, _, _, cx| cx.emit(HostEditorEvent::Closed)));
        header(title, cx).child(save).child(close)
    }

    /// The message for the first problem shown at `spot`.
    pub(super) fn error_at(&self, at: Spot) -> Option<SharedString> {
        let problem = self.problems.iter().find(|p| problems::spot(p) == at)?;
        Some(problems::message(problem, |id| self.host_label(id)).into())
    }

    /// A one-line field with its caption and its problem, if any.
    pub(super) fn text_field(
        &self,
        caption: &str,
        input: &Entity<InputState>,
        at: Option<Spot>,
        cx: &mut Context<Self>,
    ) -> Div {
        let error = at.and_then(|at| self.error_at(at));
        // Tests find the field by its caption key, e.g. `field-hosts.address`.
        let selector = format!("field-{caption}");
        let control = div()
            .debug_selector(move || selector)
            .child(Input::new(input).small());
        field(t!(caption).into_owned(), control, error, cx)
    }

    fn render_main(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let inputs = &self.inputs;
        let address = self.text_field("hosts.address", &inputs.address, Some(Spot::Address), cx);
        let port = self.text_field("hosts.port", &inputs.port, Some(Spot::Port), cx);
        let group = field(
            t!("hosts.group").into_owned(),
            Select::new(&inputs.group).small(),
            None,
            cx,
        );
        section(t!("hosts.section_main").into_owned(), cx)
            .child(self.text_field("hosts.label", &inputs.label, None, cx))
            .child(two(address, div().w(px(NARROW_FIELD)).child(port)))
            .child(self.text_field("hosts.username", &inputs.username, Some(Spot::User), cx))
            .child(two(
                group,
                div()
                    .flex_1()
                    .child(self.text_field("hosts.tags", &inputs.tags, None, cx)),
            ))
    }

    fn render_login(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let identity = field(
            t!("hosts.identity").into_owned(),
            Select::new(&self.inputs.identity).small(),
            None,
            cx,
        );
        let password = self.text_field("hosts.password", &self.inputs.password, None, cx);
        section(t!("hosts.section_login").into_owned(), cx)
            .child(two(identity, div().flex_1().child(password)))
            .child(muted(t!("hosts.identity_hint").into_owned(), cx).text_xs())
    }

    fn render_connection(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let inputs = &self.inputs;
        let keepalive = self.text_field(
            "hosts.keepalive",
            &inputs.keepalive,
            Some(Spot::Keepalive),
            cx,
        );
        let env = field(
            t!("hosts.env").into_owned(),
            Textarea::new(&inputs.env),
            self.error_at(Spot::Env),
            cx,
        );
        section(t!("hosts.section_connection").into_owned(), cx)
            .child(div().w(px(MEDIUM_FIELD)).child(keepalive))
            .child(env)
            .child(self.text_field("hosts.startup_command", &inputs.startup_command, None, cx))
    }

    fn render_look(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let color = self.text_field("hosts.color", &self.inputs.color, Some(Spot::Color), cx);
        let notes = field(
            t!("hosts.notes").into_owned(),
            Textarea::new(&self.inputs.notes),
            None,
            cx,
        );
        section(t!("hosts.section_look").into_owned(), cx)
            .child(div().w(px(MEDIUM_FIELD)).child(color))
            .child(notes)
    }

    fn render_delete(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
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

/// Two fields side by side: the first takes the room left by the second.
pub(super) fn two(first: impl IntoElement, second: impl IntoElement) -> Div {
    h_flex()
        .gap_3()
        .items_start()
        .child(div().flex_1().child(first))
        .child(second)
}
