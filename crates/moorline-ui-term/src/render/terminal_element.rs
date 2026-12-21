//! The gpui element of the grid: it fills its parent, asks the view for a frame in prepaint
//! and paints it (see `paint.rs`); it also registers the input handler and the pointer.

use super::{PreparedFrame, paint_frame};
use crate::view::TerminalView;
use gpui::{
    App, Bounds, ContentMask, CursorStyle, Element, ElementId, ElementInputHandler, Entity,
    FocusHandle, GlobalElementId, Hitbox, HitboxBehavior, InspectorElementId, LayoutId, Pixels,
    Style, Window, relative,
};
use std::panic::Location;
use std::rc::Rc;

pub(crate) struct TerminalElement {
    view: Entity<TerminalView>,
    focus: FocusHandle,
}

impl TerminalElement {
    pub(crate) fn new(view: Entity<TerminalView>, focus: FocusHandle) -> Self {
        Self { view, focus }
    }
}

pub(crate) struct TerminalPrepaint {
    frame: Rc<PreparedFrame>,
    hitbox: Hitbox,
    pointer: CursorStyle,
}

impl Element for TerminalElement {
    type RequestLayoutState = ();
    type PrepaintState = TerminalPrepaint;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let (frame, pointer) = self.view.update(cx, |view, cx| {
            (view.prepare_frame(bounds, window, cx), view.pointer_style())
        });
        TerminalPrepaint {
            frame,
            hitbox: window.insert_hitbox(bounds, HitboxBehavior::Normal),
            pointer,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        window.handle_input(
            &self.focus,
            ElementInputHandler::new(bounds, self.view.clone()),
            cx,
        );
        window.set_cursor_style(prepaint.pointer, &prepaint.hitbox);
        let frame = prepaint.frame.clone();
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            paint_frame(&frame, window, cx);
        });
    }
}
