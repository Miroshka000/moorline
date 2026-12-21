//! Drawing the host editor: what to do with it on top, then one scrolling form in sections.

use super::problems::{self, Spot};
use super::view::{HostEditor, HostEditorEvent};
use crate::common::{field, muted, render_notice};
use crate::look::{
    NoColor, ROOM_FOR_TITLES, Section, color_row, page_bar, select_field, soft_scroll, text_button,
    text_field,
};
use gpui::{
    App, Context, Div, Entity, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, Styled, Window, container_query, div, px,
};
use gpui_component::button::ButtonVariants as _;
use gpui_component::input::{InputState, Textarea};
use gpui_component::{ActiveTheme, h_flex, v_flex};
use rust_i18n::t;

/// Width of the port and keepalive fields.
pub(super) const NARROW_FIELD: f32 = 100.;

impl Render for HostEditor {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = v_flex()
            .id("host-editor")
            .size_full()
            .bg(cx.theme().background);
        let editor = cx.entity();
        let form = container_query(move |size, _, cx| {
            let wide = size.width >= ROOM_FOR_TITLES;
            editor.update(cx, |editor, cx| editor.render_form(wide, cx))
        });
        self.wire_actions(root, cx)
            .child(self.render_bar(cx))
            .child(render_notice("notice", &self.notice, cx))
            .child(div().flex_1().min_h_0().w_full().child(form))
    }
}

impl HostEditor {
    fn render_form(&self, wide: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let sections = [
            self.render_main(cx),
            self.render_login(cx),
            self.render_jumps(cx),
            self.render_proxy(cx),
            self.render_connection(cx),
            self.render_agent(cx),
            self.render_notes(cx),
        ];
        soft_scroll(
            div()
                .id("host-form")
                .size_full()
                .children(sections.map(|section| section.lay_out(wide, cx)))
                .children(self.render_delete(cx)),
        )
    }

    fn render_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let save = text_button("host-save", t!("common.save").into_owned())
            .primary()
            .debug_selector(|| "host-save".into())
            .loading(self.saving)
            .tooltip(t!("common.save_hint").into_owned())
            .on_click(cx.listener(|this, _, window, cx| this.save(window, cx)));
        let close = text_button("host-close", t!("common.close").into_owned())
            .ghost()
            .on_click(cx.listener(|_, _, _, cx| cx.emit(HostEditorEvent::Closed)));
        page_bar(cx).child(save).child(close)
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
            .child(text_field(input));
        field(t!(caption).into_owned(), control, error, cx)
    }

    fn render_main(&self, cx: &mut Context<Self>) -> Section {
        let inputs = &self.inputs;
        let address = self.text_field("hosts.address", &inputs.address, Some(Spot::Address), cx);
        let port = self.text_field("hosts.port", &inputs.port, Some(Spot::Port), cx);
        let group = field(
            t!("hosts.group").into_owned(),
            select_field(&inputs.group),
            None,
            cx,
        );
        Section::new(t!("hosts.section_main").into_owned())
            .child(self.text_field("hosts.label", &inputs.label, None, cx))
            .child(self.render_color(cx))
            .child(two(address, div().w(px(NARROW_FIELD)).child(port)))
            .child(self.text_field("hosts.username", &inputs.username, Some(Spot::User), cx))
            .child(two(
                group,
                div()
                    .flex_1()
                    .child(self.text_field("hosts.tags", &inputs.tags, None, cx)),
            ))
    }

    /// The color of the host's line, wherever the host is named.
    fn render_color(&self, cx: &mut Context<Self>) -> Div {
        let none = NoColor {
            name: t!("colors.none").into_owned(),
            color: None,
        };
        let pick = on_take(cx, |this, hex, cx| {
            this.inputs.color = hex;
            cx.notify();
        });
        let colors = color_row("host-color", none, self.inputs.color.as_deref(), pick, cx);
        field(t!("hosts.color").into_owned(), colors, None, cx)
    }

    fn render_login(&self, cx: &mut Context<Self>) -> Section {
        let identity = field(
            t!("hosts.identity").into_owned(),
            select_field(&self.inputs.identity),
            None,
            cx,
        );
        let password = self.text_field("hosts.password", &self.inputs.password, None, cx);
        Section::new(t!("hosts.section_login").into_owned())
            .child(two(identity, div().flex_1().child(password)))
            .child(muted(t!("hosts.identity_hint").into_owned(), cx).text_xs())
    }

    fn render_connection(&self, cx: &mut Context<Self>) -> Section {
        let inputs = &self.inputs;
        let keepalive = self.text_field(
            "hosts.keepalive",
            &inputs.keepalive,
            Some(Spot::Keepalive),
            cx,
        );
        let env = field(
            t!("hosts.env").into_owned(),
            Textarea::new(&inputs.env).font_family(cx.theme().mono_font_family.clone()),
            self.error_at(Spot::Env),
            cx,
        );
        Section::new(t!("hosts.section_connection").into_owned())
            .child(div().w(px(NARROW_FIELD)).child(keepalive))
            .child(env)
            .child(self.text_field("hosts.startup_command", &inputs.startup_command, None, cx))
    }

    fn render_notes(&self, _: &mut Context<Self>) -> Section {
        Section::new(t!("hosts.notes").into_owned()).child(Textarea::new(&self.inputs.notes))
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

/// What a row of choices does with the one taken.
pub(super) fn on_take<T: 'static>(
    cx: &Context<HostEditor>,
    take: impl Fn(&mut HostEditor, T, &mut Context<HostEditor>) + 'static,
) -> impl Fn(T, &mut Window, &mut App) + 'static {
    let editor = cx.weak_entity();
    move |value, _, cx| {
        let _closed = editor.update(cx, |editor, cx| take(editor, value, cx));
    }
}
