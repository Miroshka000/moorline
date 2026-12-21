//! The hosts of the column: the host's line, its name, its agent mode when it is not the usual
//! one, files and the editor under the pointer, and a menu.

use super::{HostSidebar, SidebarEvent, column_row, host_menu, indent};
use crate::agent_modes::mode_label;
use crate::prefs::Prefs;
use gpui::{
    AnyElement, App, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement,
    SharedString, Stateful, StatefulInteractiveElement, Styled, div, px,
};
use gpui_component::menu::ContextMenuExt as _;
use gpui_component::tooltip::Tooltip;
use gpui_component::{ActiveTheme as _, h_flex};
use gpui_kit_assets::IconName;
use moorline_api::agent::AgentMode;
use moorline_api::ids::HostId;
use moorline_api::model::Host;
use moorline_ui_panels::look::{
    HostLine, Touch, Touched, host_address, host_color, icon_button, inked,
};
use rust_i18n::t;

/// Height of a host row.
pub(super) const HOST_HEIGHT: f32 = 28.;

impl HostSidebar {
    /// A host: a click connects, the right button opens its menu. Tests find it as
    /// `sidebar-host-<label>`.
    pub(super) fn render_host(
        &self,
        host: &Host,
        depth: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let touch = Touch::default();
        let here = self.active_host == Some(host.id);
        let live = self.directory.read(cx).session(host.id).is_some();
        let note = div().pr_1().children(self.mode_note(host.agent_mode, cx));
        let note = touch.follow("note", false, |shown| note.opacity(1. - shown));
        let buttons = self.host_buttons(host.id, cx);
        let buttons = touch.follow("buttons", false, |shown| buttons.opacity(shown));
        let name = inked(&touch, "name", here || live, host.label.clone(), cx);
        let row = self
            .host_row(host, &touch, cx)
            .pl(indent(depth))
            .pr_2()
            .gap_2p5()
            .child(self.mark(host, &touch, cx))
            .child(div().flex_1().min_w_0().child(name))
            .child(h_flex().flex_none().relative().child(note).child(buttons));
        self.with_menu(row, host, cx)
    }

    /// The folded column's host: its line and two letters.
    pub(super) fn render_short(
        &self,
        host: &Host,
        name: Option<&String>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let touch = Touch::default();
        let tip = SharedString::from(format!("{} · {}", host.label, host_address(host)));
        let here = self.active_host == Some(host.id);
        let live = self.directory.read(cx).session(host.id).is_some();
        let name = name.map(|name| inked(&touch, "name", here || live, name.clone(), cx));
        let row = self
            .host_row(host, &touch, cx)
            .pl(indent(0))
            .gap_1p5()
            .text_xs()
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .child(self.mark(host, &touch, cx))
            .children(name);
        self.with_menu(row, host, cx)
    }

    /// What both looks of a host row share.
    fn host_row(&self, host: &Host, touch: &Touch, cx: &mut Context<Self>) -> Stateful<Div> {
        let (id, label) = (host.id, host.label.clone());
        let here = (self.active_host == Some(id)).then_some(&self.berth);
        column_row(host_element_id(id), here, touch, cx)
            .debug_selector(move || format!("sidebar-host-{label}"))
            .h(px(HOST_HEIGHT))
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(SidebarEvent::Connect(id))))
    }

    /// The host's line; the pointer pulls it a little longer.
    fn mark(&self, host: &Host, touch: &Touch, cx: &App) -> Touched {
        let state = self.directory.read(cx).line(host.id);
        let color = host_color(host, cx);
        let here = self.active_host == Some(host.id);
        touch.follow("mark", here, move |share| {
            HostLine::mark(color, state).stretched(share)
        })
    }

    /// The agent mode, when it is not the one new hosts get; "no questions" is a warning.
    fn mode_note(&self, mode: AgentMode, cx: &App) -> Option<impl IntoElement + use<>> {
        let usual = Prefs::agent(cx).map_or(AgentMode::default(), |agent| agent.default_mode);
        let theme = cx.theme();
        let color = if mode == AgentMode::Bypass {
            theme.warning
        } else {
            theme.muted_foreground
        };
        (mode != usual).then(|| {
            div()
                .text_xs()
                .font_weight(FontWeight::NORMAL)
                .text_color(color)
                .child(mode_label(mode).to_lowercase())
        })
    }

    /// Files and the editor of a host, one click away while the pointer is over its row.
    fn host_buttons(&self, host: HostId, cx: &mut Context<Self>) -> Div {
        let button = |name: &str, icon: IconName, tip: std::borrow::Cow<'static, str>| {
            let id = SharedString::from(format!("{name}-{host}"));
            icon_button(id, icon, tip.into_owned()).small()
        };
        h_flex()
            .absolute()
            .right_0()
            .child(
                button("host-sftp", IconName::Folders, t!("sidebar.sftp")).on_click(cx.listener(
                    move |_, _, _, cx| {
                        cx.stop_propagation();
                        cx.emit(SidebarEvent::OpenSftp(host));
                    },
                )),
            )
            .child(
                button("host-edit", IconName::Pencil, t!("sidebar.edit")).on_click(cx.listener(
                    move |_, _, _, cx| {
                        cx.stop_propagation();
                        cx.emit(SidebarEvent::EditHost(host));
                    },
                )),
            )
    }

    fn with_menu(&self, row: Stateful<Div>, host: &Host, cx: &Context<Self>) -> AnyElement {
        let (id, mode, sidebar) = (host.id, host.agent_mode, cx.weak_entity());
        // The menu takes the text style of what it hangs on.
        div()
            .id(SharedString::from(format!("host-menu-{id}")))
            .flex_none()
            .child(row)
            .context_menu(move |menu, _, _| host_menu(menu, id, mode, &sidebar))
            .into_any_element()
    }
}

fn host_element_id(id: HostId) -> SharedString {
    SharedString::from(format!("host-{id}"))
}
