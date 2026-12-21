//! The host editor's sections with their own controls: jump chain and proxy.

use super::problems::Spot;
use super::proxy::ProxyType;
use super::render::{NARROW_FIELD, on_take, two};
use super::view::HostEditor;
use crate::common::{element_id, field, muted};
use crate::look::{IconName, Section, icon_button, segments, select_field};
use gpui::prelude::FluentBuilder as _;
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Styled, div, px};
use gpui_component::{Disableable as _, h_flex};
use moorline_api::ids::HostId;
use rust_i18n::t;

impl HostEditor {
    pub(super) fn render_jumps(&self, cx: &mut Context<Self>) -> Section {
        let rows: Vec<AnyElement> = (self.inputs.jump_hosts.iter().enumerate())
            .map(|(index, id)| self.render_jump(index, *id, cx))
            .collect();
        let add = field(
            t!("hosts.jump_add").into_owned(),
            select_field(&self.inputs.jump_add),
            self.error_at(Spot::Jumps),
            cx,
        );
        Section::new(t!("hosts.section_jumps").into_owned())
            .child(self.render_route(cx))
            .children(rows)
            .child(add)
    }

    /// One hop: its place in the chain, up, down, remove.
    fn render_jump(&self, index: usize, id: HostId, cx: &mut Context<Self>) -> AnyElement {
        let last = index + 1 == self.inputs.jump_hosts.len();
        let button = |name: &str, icon: IconName, tip: &str| {
            let id = element_id(&format!("jump-{name}"), index);
            icon_button(id, icon, t!(tip).into_owned())
        };
        h_flex()
            .gap_1()
            .child(muted(format!("{}.", index + 1), cx).w(px(20.)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(self.host_label(id)),
            )
            .child(
                button("up", IconName::ArrowUp, "hosts.jump_up")
                    .disabled(index == 0)
                    .on_click(cx.listener(move |this, _, _, cx| this.move_jump(index, true, cx))),
            )
            .child(
                button("down", IconName::ArrowDown, "hosts.jump_down")
                    .disabled(last)
                    .on_click(cx.listener(move |this, _, _, cx| this.move_jump(index, false, cx))),
            )
            .child(
                button("remove", IconName::Close, "hosts.jump_remove").on_click(
                    cx.listener(move |this, _, window, cx| this.remove_jump(index, window, cx)),
                ),
            )
            .into_any_element()
    }

    pub(super) fn render_proxy(&self, cx: &mut Context<Self>) -> Section {
        let kind = self.inputs.proxy_type;
        let kinds = segments(
            "proxy-kind",
            ProxyType::ALL.map(|kind| (kind, proxy_label(kind))),
            kind,
            on_take(cx, |this, kind, cx| this.set_proxy_type(kind, cx)),
        );
        Section::new(t!("hosts.section_proxy").into_owned())
            .child(h_flex().child(kinds))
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
            select_field(&inputs.proxy_identity),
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
