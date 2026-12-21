//! The way to a host drawn as the lines it is made of: this computer, every jump host, the host.

use super::view::HostEditor;
use crate::look::{LineState, Rope, Towards, host_color, parse_color};
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Styled, div, px};
use gpui_component::{ActiveTheme, h_flex};
use rust_i18n::t;

const ROPE_WIDTH: f32 = 28.;

impl HostEditor {
    /// "This computer → bastion → db-1": each rope in the color of the host it leads to.
    pub(super) fn render_route(&self, cx: &Context<Self>) -> Div {
        let quiet = cx.theme().muted_foreground;
        let jumps = self.inputs.jump_hosts.iter().map(|id| {
            let host = self.hosts.iter().find(|host| host.id == *id);
            let color = host.map_or(quiet, |host| host_color(host, cx));
            (self.host_label(*id), color)
        });
        let typed = self.inputs.label.read(cx).value().trim().to_owned();
        let name = if typed.is_empty() {
            t!("hosts.this_host").into_owned()
        } else {
            typed
        };
        let color = (self.inputs.color.as_deref())
            .and_then(parse_color)
            .unwrap_or(quiet);
        let stops: Vec<AnyElement> = jumps
            .chain([(name, color)])
            .flat_map(|(name, color)| {
                let rope = Rope::new(color, LineState::Live, Towards::End);
                [
                    div().w(px(ROPE_WIDTH)).child(rope).into_any_element(),
                    div().child(name).into_any_element(),
                ]
            })
            .collect();
        h_flex()
            .flex_wrap()
            .gap_2()
            .text_sm()
            .child(t!("hosts.this_computer").into_owned())
            .children(stops)
    }
}
