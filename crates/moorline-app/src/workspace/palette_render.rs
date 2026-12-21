//! Drawing the palette over the window: it drops into its place, and rises out of it.

use super::Workspace;
use crate::palette::{CommandPalette, PaletteScope};
use crate::shell::STRIP_HEIGHT;
use gpui::{
    AnimationExt as _, AnyElement, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Styled as _, Window, deferred, div, prelude::FluentBuilder as _, px,
};
use moorline_ui_panels::look::appear;

/// Distance of the palette from the strip, and of quick connect from the window's edge: it hangs
/// under the plate that opens it.
const PALETTE_GAP: f32 = 8.;
/// How far the palette drops while it appears.
const PALETTE_DROP: f32 = 10.;

impl Workspace {
    /// The open palette, or the one that was just closed.
    pub(super) fn render_palette(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        match self.palette.clone() {
            Some(palette) => Some(palette_overlay(palette, cx).into_any_element()),
            None => self.render_leaving_palette(window, cx),
        }
    }

    /// The palette that was closed rises a little and fades; then it is dropped.
    fn render_leaving_palette(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let leaving = self.leaving_palette.as_ref()?;
        let shown = leaving.shown(cx.background_executor().now());
        if shown <= 0. {
            self.leaving_palette = None;
            return None;
        }
        window.request_animation_frame();
        let palette = leaving.what.clone();
        let from_plate = palette.read(cx).scope() == PaletteScope::Hosts;
        let sheet = div().absolute().inset_0().occlude();
        let rising = div()
            .relative()
            .top(px(PALETTE_DROP * (shown - 1.)))
            .opacity(shown)
            .child(palette)
            .child(sheet);
        Some(palette_place(from_plate, rising).into_any_element())
    }
}

/// The palette over the window. It drops into its place.
fn palette_overlay(palette: Entity<CommandPalette>, cx: &Context<Workspace>) -> impl IntoElement {
    let from_plate = palette.read(cx).scope() == PaletteScope::Hosts;
    let id = ("palette-drops", palette.entity_id());
    let dropping = div()
        .occlude()
        .child(palette)
        .with_animation(id, appear(), |palette, share| {
            palette
                .relative()
                .top(px(PALETTE_DROP * (share - 1.)))
                .opacity(share)
        });
    palette_place(from_plate, dropping)
}

/// Quick connect hangs under the plate that opens it, the palette of everything stands in the
/// middle.
fn palette_place(from_plate: bool, palette: impl IntoElement) -> impl IntoElement {
    let place = div()
        .absolute()
        .top(STRIP_HEIGHT + px(PALETTE_GAP))
        .left_0()
        .right_0()
        .flex()
        .map(|place| match from_plate {
            true => place.pl(px(PALETTE_GAP)),
            false => place.justify_center(),
        })
        .child(palette);
    deferred(place).with_priority(1)
}
