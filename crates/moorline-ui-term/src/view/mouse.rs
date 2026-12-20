//! Mouse buttons and movement: reports to full-screen apps that asked for the mouse (Shift keeps
//! it local), otherwise selection, links, the scrollbar and right-click copy or paste.

use super::TerminalView;
use super::links::opens_links;
use gpui::{
    Context, Modifiers as GpuiModifiers, ModifiersChangedEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, Window,
};
use moorline_api::term::{
    Modifiers, MouseAction, MouseButton as TermButton, MouseReporting, SelectionMode,
};

fn term_modifiers(modifiers: &GpuiModifiers) -> Modifiers {
    Modifiers {
        shift: modifiers.shift,
        alt: modifiers.alt,
        ctrl: modifiers.control,
        super_: modifiers.platform,
    }
}

fn term_button(button: MouseButton) -> Option<TermButton> {
    match button {
        MouseButton::Left => Some(TermButton::Left),
        MouseButton::Middle => Some(TermButton::Middle),
        MouseButton::Right => Some(TermButton::Right),
        MouseButton::Navigate(_) => None,
    }
}

impl TerminalView {
    pub(super) fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus_handle, cx);
        let Some(geometry) = self.draw.geometry else {
            return;
        };
        if event.button == MouseButton::Left && self.start_scrollbar_drag(event.position, cx) {
            return;
        }
        if event.button == MouseButton::Left
            && opens_links(&event.modifiers)
            && let Some(link) = self.link_at(event.position)
        {
            self.activate_link(link.target, window, cx);
            return;
        }
        if let Some(button) = term_button(event.button)
            && self.report_mouse(button, MouseAction::Press, event.position, &event.modifiers)
        {
            self.pointer.report_button = Some(button);
            return;
        }
        match event.button {
            MouseButton::Left => self.start_selection(event, &geometry, cx),
            MouseButton::Right => self.right_click(window, cx),
            #[cfg(any(target_os = "linux", target_os = "freebsd"))]
            MouseButton::Middle => self.middle_click(window, cx),
            _ => {}
        }
    }

    pub(super) fn on_mouse_up(
        &mut self,
        event: &MouseUpEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.pointer.scrollbar_drag = None;
        self.pointer.autoscroll = None;
        if let Some(button) = self.pointer.report_button.take() {
            let release = MouseAction::Release;
            self.report_mouse(button, release, event.position, &event.modifiers);
            return;
        }
        if event.button != MouseButton::Left {
            return;
        }
        if let Some(drag) = self.pointer.selection.as_mut() {
            drag.active = false;
            if !drag.dragged && drag.mode == SelectionMode::Simple {
                self.model.lock().clear_selection();
            }
            #[cfg(any(target_os = "linux", target_os = "freebsd"))]
            self.copy_to_primary(cx);
        }
        cx.notify();
    }

    pub(super) fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let near_scrollbar_before = self.scrollbar_near(self.pointer.position);
        self.pointer.position = Some(event.position);
        if near_scrollbar_before != self.scrollbar_near(self.pointer.position) {
            cx.notify();
        }
        let left_down = event.pressed_button == Some(MouseButton::Left);
        if !left_down {
            // A release the view did not see (outside the window) ends the drags.
            self.pointer.scrollbar_drag = None;
            self.end_selection_drag();
        }
        if let Some(grab) = self.pointer.scrollbar_drag {
            self.drag_scrollbar(event.position.y - grab, cx);
            return;
        }
        if self.report_motion(event) {
            return;
        }
        if left_down && self.pointer.selection.is_some_and(|drag| drag.active) {
            self.extend_selection(event.position, cx);
            self.autoscroll_if_outside(event.position, window, cx);
            return;
        }
        self.update_hovered_link(event.position, &event.modifiers, cx);
    }

    pub(super) fn on_modifiers_changed(
        &mut self,
        event: &ModifiersChangedEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(pointer) = self.pointer.position {
            self.update_hovered_link(pointer, &event.modifiers, cx);
        }
    }

    /// Writes to the shell without the typing side effects (scroll, selection).
    pub(super) fn send_to_shell(&self, bytes: Vec<u8>) {
        if let Some(writer) = &self.shell.writer
            && !writer.send(bytes)
        {
            tracing::debug!("shell gone before a mouse report");
        }
    }

    /// Sends a mouse report when a full-screen app asked for them; Shift keeps the mouse local.
    pub(super) fn report_mouse(
        &self,
        button: TermButton,
        action: MouseAction,
        position: Point<Pixels>,
        modifiers: &GpuiModifiers,
    ) -> bool {
        let Some(geometry) = self.draw.geometry else {
            return false;
        };
        let bytes = {
            let model = self.model.lock();
            if model.mouse_reporting() == MouseReporting::Off || modifiers.shift {
                return false;
            }
            let at = geometry.clamped_point(position);
            model.encode_mouse(button, action, at, term_modifiers(modifiers))
        };
        if let Some(bytes) = bytes {
            self.send_to_shell(bytes);
        }
        true
    }

    /// Drag and motion reports (modes 1002 and 1003).
    fn report_motion(&self, event: &MouseMoveEvent) -> bool {
        let reporting = self.mouse_reporting();
        let button = match (self.pointer.report_button, reporting) {
            (Some(button), MouseReporting::Drag | MouseReporting::Motion) => button,
            (None, MouseReporting::Motion) if event.pressed_button.is_none() => TermButton::None,
            (Some(_), _) => return true,
            _ => return false,
        };
        self.report_mouse(button, MouseAction::Move, event.position, &event.modifiers)
    }
}
