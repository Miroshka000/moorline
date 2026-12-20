//! The host editor's sections with their own controls: jump chain and proxy.

use super::problems::Spot;
use super::proxy::ProxyType;
use super::render::{NARROW_FIELD, two};
use super::view::HostEditor;
use crate::common::{element_id, field, muted, section};
use gpui::prelude::FluentBuilder as _;
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Styled, div, px};
use gpui_component::button::{Button, ButtonGroup, ButtonVariants as _};
use gpui_component::select::Select;
use gpui_component::{Disableable as _, Selectable as _, Sizable as _, h_flex};
use moorline_api::ids::HostId;
use rust_i18n::t;

impl HostEditor {
    pub(super) fn render_jumps(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let rows: Vec<AnyElement> = (self.inputs.jump_hosts.iter().enumerate())
            .map(|(index, id)| self.render_jump(index, *id, cx))
            .collect();
        let add = field(
            t!("hosts.jump_add").into_owned(),
            Select::new(&self.inputs.jump_add).small(),
            self.error_at(Spot::Jumps),
            cx,
        );
        section(t!("hosts.section_jumps").into_owned(), cx)
            .when(rows.is_empty(), |this| {
                this.child(muted(t!("hosts.no_jumps").into_owned(), cx))
            })
            .children(rows)
            .child(add)
    }

    /// One hop: its place in the chain, up, down, remove.
    fn render_jump(&self, index: usize, id: HostId, cx: &mut Context<Self>) -> AnyElement {
        let last = index + 1 == self.inputs.jump_hosts.len();
        let small = |name: &str, label: String| {
            Button::new(element_id(&format!("jump-{name}"), index))
                .xsmall()
                .ghost()
                .label(label)
        };
        h_flex()
            .gap_2()
            .child(muted(format!("{}.", index + 1), cx).w(px(20.)))
            .child(div().flex_1().text_sm().child(self.host_label(id)))
            .child(
                small("up", "↑".into())
                    .disabled(index == 0)
                    .on_click(cx.listener(move |this, _, _, cx| this.move_jump(index, true, cx))),
            )
            .child(
                small("down", "↓".into())
                    .disabled(last)
                    .on_click(cx.listener(move |this, _, _, cx| this.move_jump(index, false, cx))),
            )
            .child(
                small("remove", t!("hosts.jump_remove").into_owned()).on_click(
                    cx.listener(move |this, _, window, cx| this.remove_jump(index, window, cx)),
                ),
            )
            .into_any_element()
    }

    pub(super) fn render_proxy(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let kind = self.inputs.proxy_type;
        let kinds = ButtonGroup::new("proxy-kind")
            .small()
            .children(ProxyType::ALL.iter().map(|option| {
                Button::new(element_id("proxy", format!("{option:?}")))
                    .label(proxy_label(*option))
                    .selected(kind == *option)
            }))
            .on_click(cx.listener(|this, clicked: &Vec<usize>, _, cx| {
                if let Some(index) = clicked.first() {
                    this.set_proxy_type(ProxyType::ALL[*index], cx);
                }
            }));
        section(t!("hosts.section_proxy").into_owned(), cx)
            .child(kinds)
            .when(kind.is_server(), |this| {
                this.children(self.render_proxy_server(cx))
            })
            .when(kind == ProxyType::Command, |this| {
                let command = &self.inputs.proxy_command;
                this.child(self.text_field(
                    "hosts.proxy_command",
                    command,
                    Some(Spot::ProxyCommand),
                    cx,
                ))
                .child(muted(t!("hosts.proxy_command_hint").into_owned(), cx).text_xs())
            })
    }

    /// Address, port, user and password of a SOCKS5 or HTTP proxy.
    fn render_proxy_server(&self, cx: &mut Context<Self>) -> [Div; 4] {
        let inputs = &self.inputs;
        let address = self.text_field(
            "hosts.proxy_address",
            &inputs.proxy_address,
            Some(Spot::ProxyAddress),
            cx,
        );
        let port = self.text_field("hosts.port", &inputs.proxy_port, Some(Spot::ProxyPort), cx);
        let saved = field(
            t!("hosts.proxy_password").into_owned(),
            Select::new(&inputs.proxy_identity).small(),
            None,
            cx,
        );
        let new_password =
            self.text_field("hosts.proxy_new_password", &inputs.proxy_password, None, cx);
        [
            two(address, div().w(px(NARROW_FIELD)).child(port)),
            self.text_field("hosts.proxy_username", &inputs.proxy_username, None, cx),
            two(saved, div().flex_1().child(new_password)),
            muted(t!("hosts.proxy_password_hint").into_owned(), cx).text_xs(),
        ]
    }
}

fn proxy_label(kind: ProxyType) -> String {
    match kind {
        ProxyType::None => t!("hosts.proxy_none"),
        ProxyType::Socks5 => t!("hosts.proxy_socks5"),
        ProxyType::Http => t!("hosts.proxy_http"),
        ProxyType::Command => t!("hosts.proxy_command_kind"),
    }
    .into_owned()
}
