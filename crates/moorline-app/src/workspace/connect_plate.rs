use super::{QuickConnect, SHORTCUTS, Workspace, keys_here};
use crate::brand::{BrandColors, Harbor, boat_mark};
use crate::palette::PaletteScope;
use crate::shell::{PLATE_BOAT_LEFT, PLATE_BOAT_WIDTH, TRAFFIC_LIGHTS};
use gpui::{
    Action, AnimationExt as _, Context, Div, FontWeight, InteractiveElement as _, IntoElement,
    Keystroke, ParentElement as _, Pixels, StatefulInteractiveElement as _, Styled as _, Window,
    div, prelude::FluentBuilder as _, px, relative,
};
use gpui_component::kbd::Kbd;
use gpui_component::tooltip::Tooltip;
use gpui_component::{ActiveTheme as _, h_flex};
use moorline_ui_panels::look::glide;
use rust_i18n::t;

/// How far the boat leans when the pointer is over the plate, in radians.
const HOVER_LEAN: f32 = 0.16;
/// How hard a wave rocks it, in radians per second, and when it counts as calm: it is so small
/// that less could not be seen.
const WAVE: f32 = 1.5;
const CALM: f32 = 0.012;
/// Thickness of the waterline that shows how far the transfers are.
const WATERLINE: Pixels = px(3.);

/// The plate in the window's corner: the app's icon, flush with the corner and as wide as the
/// left column. A click opens quick connect. While files are on their way, a line along its
/// bottom edge shows how far they are.
pub(super) fn connect_plate(
    workspace: &Workspace,
    cx: &mut Context<Workspace>,
) -> impl IntoElement + use<> {
    let colors = BrandColors::of(cx.theme());
    let hover = cx.theme().primary_hover;
    let column = workspace.sidebar.read(cx);
    let (width, folded) = (column.width(), column.is_collapsed());
    let share = workspace.transfers.share();
    h_flex()
        .id("connect-plate")
        .debug_selector(|| "connect-plate".to_owned())
        // The strip around it moves the window; the plate takes clicks.
        .occlude()
        .relative()
        .h_full()
        .flex_none()
        .overflow_hidden()
        .gap_2p5()
        .pl(TRAFFIC_LIGHTS + PLATE_BOAT_LEFT)
        .bg(colors.plate)
        .text_color(colors.on_plate)
        .cursor_pointer()
        .hover(move |plate| plate.bg(hover))
        .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
            this.boat.head(if *hovered { HOVER_LEAN } else { 0. });
            cx.notify();
        }))
        .on_click(cx.listener(|this, _, window, cx| {
            this.toggle_palette(PaletteScope::Hosts, window, cx);
        }))
        .child(boat_mark(PLATE_BOAT_WIDTH, workspace.boat.lean(), colors))
        .map(|plate| match folded {
            true => plate.tooltip(|window, cx| {
                Tooltip::new(t!("workspace.quick_connect").into_owned()).build(window, cx)
            }),
            false => plate.child(plate_label()),
        })
        .children(share.map(|share| waterline(share, colors)))
        .with_spring("plate-width", glide().to(width), |plate, width| {
            plate.w(width)
        })
}

impl Workspace {
    /// A wave passes the small boat: something good happened (a host answered, the vault opened).
    pub fn rock_boat(&mut self, cx: &mut Context<Self>) {
        self.boat.nudge(WAVE);
        cx.notify();
    }

    /// Moves the small boat on; it asks for frames until it lies still.
    pub(super) fn sail_boat(&mut self, window: &Window, cx: &Context<Self>) {
        let now = cx.background_executor().now();
        if cx.reduce_motion() {
            self.boat = Harbor::default();
        } else if self.boat.rock_on(now, CALM) {
            window.request_animation_frame();
        }
    }
}

/// How far the transfers are, as the water along the plate.
fn waterline(share: f32, colors: BrandColors) -> impl IntoElement {
    div()
        .absolute()
        .left_0()
        .bottom_0()
        .h(WATERLINE)
        .bg(colors.fold)
        .with_spring("waterline", glide().to(share), |line, share| {
            line.w(relative(share.clamp(0., 1.)))
        })
}

/// "Connect" and its keys.
fn plate_label() -> Div {
    h_flex()
        .flex_1()
        .min_w_0()
        .pr_3()
        .justify_between()
        .whitespace_nowrap()
        .overflow_hidden()
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .child(t!("workspace.quick_connect").into_owned()),
        )
        .children(keys_text(&QuickConnect).map(|keys| div().text_xs().child(keys)))
}

/// The keys of an app command as people write them: `Ctrl+Shift+T`, `⌘T`.
pub fn keys_text(action: &dyn Action) -> Option<String> {
    SHORTCUTS
        .iter()
        .find(|shortcut| (shortcut.action)().partial_eq(action))
        .and_then(|shortcut| Keystroke::parse(keys_here(shortcut)).ok())
        .map(|keys| Kbd::format(&keys))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::TogglePalette;

    #[test]
    fn keys_are_written_as_on_the_keyboard() {
        let connect = keys_text(&QuickConnect).expect("quick connect has keys");
        let palette = keys_text(&TogglePalette).expect("the palette has keys");
        assert_ne!(connect, palette);
        if !cfg!(target_os = "macos") {
            assert_eq!(connect, "Ctrl+Shift+T");
        }
    }
}
