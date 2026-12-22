//! What the workspace shows while no tab is open: the hosts to connect to, or how to get the
//! first one.

use super::connect_plate::keys_text;
use super::{NewLocalTerminal, TogglePalette, Workspace};
use crate::brand::{BrandColors, boat_mark};
use gpui::{
    Action, AnyElement, Context, Focusable as _, FontWeight, InteractiveElement as _, IntoElement,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use gpui_component::button::ButtonVariants as _;
use gpui_component::{ActiveTheme as _, h_flex, v_flex};
use moorline_ui_panels::look::text_button;
use rust_i18n::t;

/// Width of the list of hosts and of the welcome.
const LIST_WIDTH: f32 = 640.;
const WELCOME_WIDTH: f32 = 420.;
/// Side of the icon over the welcome and the hull of its boat.
const ICON_SIDE: f32 = 72.;
const ICON_BOAT: f32 = 46.;

impl Workspace {
    /// The hosts, ready to be searched and connected to; without hosts, the way to the first one.
    pub(super) fn render_start(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.directory.read(cx).hosts().is_empty() {
            return self.render_welcome(window, cx);
        }
        let list = self.start_list(window, cx);
        let commands: Vec<AnyElement> = [
            (
                t!("workspace.all_commands"),
                Box::new(TogglePalette) as Box<dyn Action>,
            ),
            (t!("actions.new_local_terminal"), Box::new(NewLocalTerminal)),
        ]
        .into_iter()
        .map(|(name, action)| command_hint(name.into_owned(), action, cx))
        .collect();
        v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .items_center()
            .px_6()
            .pt_8()
            .pb_3()
            .child(
                v_flex()
                    .w_full()
                    .max_w(px(LIST_WIDTH))
                    .flex_1()
                    .min_h_0()
                    .child(list),
            )
            .child(h_flex().flex_none().pt_3().gap_6().children(commands))
            .into_any_element()
    }

    /// No hosts yet: add one by hand, or bring those of `~/.ssh/config`. It holds the focus of the
    /// list, which takes its place once there are hosts: a focus that is not on the screen would
    /// leave the workspace without its shortcuts.
    fn render_welcome(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let focus = self.start_list(window, cx).focus_handle(cx);
        let colors = BrandColors::of(cx.theme());
        let muted = cx.theme().muted_foreground;
        let icon = h_flex()
            .size(px(ICON_SIDE))
            .justify_center()
            .bg(colors.plate)
            // The corner of the app's icon, at this size.
            .rounded(px(ICON_SIDE * 0.22))
            // It rocks together with the small one in the corner.
            .child(boat_mark(px(ICON_BOAT), self.boat.lean(), colors));
        let by_hand = text_button("workspace-new-host", t!("workspace.new_host").into_owned())
            .debug_selector(|| "workspace-new-host".to_owned())
            .primary()
            .on_click(cx.listener(|this, _, window, cx| this.open_host_editor(None, window, cx)));
        let import = text_button("workspace-import", t!("sidebar.import").into_owned())
            .debug_selector(|| "workspace-import".to_owned())
            .on_click(cx.listener(|this, _, window, cx| this.open_import(window, cx)));
        v_flex()
            .track_focus(&focus)
            .flex_1()
            .h_full()
            .items_center()
            .justify_center()
            .child(
                v_flex()
                    .w(px(WELCOME_WIDTH))
                    .gap_4()
                    .child(icon)
                    .child(
                        div()
                            .text_xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t!("workspace.welcome").into_owned()),
                    )
                    .child(
                        div()
                            .text_color(muted)
                            .child(t!("workspace.welcome_hint").into_owned()),
                    )
                    .child(h_flex().pt_2().gap_2().child(by_hand).child(import)),
            )
            .into_any_element()
    }
}

/// A command with its keys, quiet; a click runs it.
fn command_hint(name: String, action: Box<dyn Action>, cx: &Context<Workspace>) -> AnyElement {
    let theme = cx.theme();
    let (ink, quiet) = (theme.foreground, theme.muted_foreground);
    let keys = keys_text(action.as_ref());
    h_flex()
        .id(gpui::SharedString::from(format!("hint-{}", action.name())))
        .gap_2()
        .text_color(quiet)
        .cursor_pointer()
        .hover(move |hint| hint.text_color(ink))
        .child(name)
        .children(keys.map(|keys| div().text_xs().child(keys)))
        .on_click(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx))
        .into_any_element()
}
