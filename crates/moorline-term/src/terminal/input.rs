//! Input from the view in the remote's terms: keys, mouse, paste, focus. wezterm encodes them
//! (DECCKM, modifyOtherKeys, mouse modes and encodings, bracketed paste, alternate scroll),
//! except the kitty keyboard protocol, which wezterm implements only in its GUI.

use super::kitty_keys;
use super::replies::Replies;
use moorline_api::term::{Key, Modifiers, MouseAction, MouseButton, MouseReporting, Outbound};
use termwiz::input::KeyboardEncoding;
use wezterm_term::{KeyCode, KeyModifiers, MouseEvent, MouseEventKind, Terminal};

pub(super) fn encode_key(
    term: &mut Terminal,
    replies: &Replies,
    key: &Key,
    mods: Modifiers,
) -> Outbound {
    if let KeyboardEncoding::Kitty(flags) = term.get_keyboard_encoding()
        && let Some(bytes) = kitty_keys::encode(key, mods, flags.bits())
    {
        return bytes;
    }
    if let Err(error) = term.key_down(key_code(key), key_modifiers(mods)) {
        tracing::debug!(%error, "key has no encoding");
    }
    replies.collect(term)
}

pub(super) fn encode_paste(term: &mut Terminal, replies: &Replies, text: &str) -> Outbound {
    // wezterm drops paste brackets from the text in one pass, so `ESC[20` `ESC[201~` `1~` leaves
    // an end bracket behind and the rest would run as typed: no control character but tab and
    // line breaks goes in (security finding I5-02).
    let text: String = text
        .chars()
        .filter(|&c| matches!(c, '\t' | '\n' | '\r') || !c.is_control())
        .collect();
    if let Err(error) = term.send_paste(&text) {
        tracing::warn!(%error, "paste was not encoded");
    }
    replies.collect(term)
}

/// `y` is the row on the live screen.
pub(super) fn encode_mouse(
    term: &mut Terminal,
    replies: &Replies,
    (button, action): (MouseButton, MouseAction),
    (x, y): (usize, i64),
    mods: Modifiers,
) -> Option<Outbound> {
    let event = MouseEvent {
        kind: match action {
            MouseAction::Press => MouseEventKind::Press,
            MouseAction::Release => MouseEventKind::Release,
            MouseAction::Move => MouseEventKind::Move,
        },
        x,
        y,
        x_pixel_offset: 0,
        y_pixel_offset: 0,
        button: mouse_button(button),
        modifiers: key_modifiers(mods),
    };
    if let Err(error) = term.mouse_event(event) {
        tracing::debug!(%error, "mouse event has no encoding");
    }
    non_empty(replies.collect(term))
}

pub(super) fn encode_focus(
    term: &mut Terminal,
    replies: &Replies,
    focused: bool,
) -> Option<Outbound> {
    term.focus_changed(focused);
    non_empty(replies.collect(term))
}

pub(super) fn mouse_reporting(term: &Terminal) -> MouseReporting {
    if term.any_event_mouse_enabled() {
        MouseReporting::Motion
    } else if term.button_event_mouse_enabled() {
        MouseReporting::Drag
    } else if term.mouse_tracking_enabled() {
        MouseReporting::Click
    } else {
        MouseReporting::Off
    }
}

fn non_empty(bytes: Outbound) -> Option<Outbound> {
    (!bytes.is_empty()).then_some(bytes)
}

fn key_code(key: &Key) -> KeyCode {
    match *key {
        Key::Char(c) => KeyCode::Char(c),
        Key::Enter => KeyCode::Enter,
        Key::Tab => KeyCode::Tab,
        Key::Backspace => KeyCode::Backspace,
        Key::Escape => KeyCode::Escape,
        Key::Delete => KeyCode::Delete,
        Key::Insert => KeyCode::Insert,
        Key::Home => KeyCode::Home,
        Key::End => KeyCode::End,
        Key::PageUp => KeyCode::PageUp,
        Key::PageDown => KeyCode::PageDown,
        Key::Up => KeyCode::UpArrow,
        Key::Down => KeyCode::DownArrow,
        Key::Left => KeyCode::LeftArrow,
        Key::Right => KeyCode::RightArrow,
        Key::F(n) => KeyCode::Function(n),
    }
}

fn key_modifiers(mods: Modifiers) -> KeyModifiers {
    let mut out = KeyModifiers::NONE;
    for (on, flag) in [
        (mods.shift, KeyModifiers::SHIFT),
        (mods.alt, KeyModifiers::ALT),
        (mods.ctrl, KeyModifiers::CTRL),
        (mods.super_, KeyModifiers::SUPER),
    ] {
        if on {
            out |= flag;
        }
    }
    out
}

/// One wheel event is one step: in the alternate screen of an app that does not read the
/// mouse it becomes one arrow key.
fn mouse_button(button: MouseButton) -> wezterm_term::MouseButton {
    use wezterm_term::MouseButton as Wz;
    match button {
        MouseButton::Left => Wz::Left,
        MouseButton::Middle => Wz::Middle,
        MouseButton::Right => Wz::Right,
        MouseButton::WheelUp => Wz::WheelUp(1),
        MouseButton::WheelDown => Wz::WheelDown(1),
        MouseButton::WheelLeft => Wz::WheelLeft(1),
        MouseButton::WheelRight => Wz::WheelRight(1),
        MouseButton::None => Wz::None,
    }
}
