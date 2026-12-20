//! Input encoding in xterm style: keys (with DECCKM and modifier parameters), bracketed paste and
//! mouse reports (X10 and SGR).

use super::Modes;
use moorline_api::term::{
    GridPoint, Key, Modifiers, MouseAction, MouseButton, MouseReporting, Outbound,
};

pub(super) fn encode_key(key: &Key, mods: Modifiers, app_cursor: bool) -> Outbound {
    let modifier = 1 + u8::from(mods.shift) + 2 * u8::from(mods.alt) + 4 * u8::from(mods.ctrl);
    match key {
        Key::Char(c) => encode_char(*c, mods),
        Key::Enter => alt_prefixed(b"\r", mods),
        Key::Tab if mods.shift => b"\x1b[Z".to_vec(),
        Key::Tab => alt_prefixed(b"\t", mods),
        Key::Backspace if mods.ctrl => alt_prefixed(b"\x08", mods),
        Key::Backspace => alt_prefixed(b"\x7f", mods),
        Key::Escape => alt_prefixed(b"\x1b", mods),
        Key::Up => cursor_key('A', modifier, app_cursor),
        Key::Down => cursor_key('B', modifier, app_cursor),
        Key::Right => cursor_key('C', modifier, app_cursor),
        Key::Left => cursor_key('D', modifier, app_cursor),
        Key::Home => cursor_key('H', modifier, app_cursor),
        Key::End => cursor_key('F', modifier, app_cursor),
        Key::Insert => tilde_key(2, modifier),
        Key::Delete => tilde_key(3, modifier),
        Key::PageUp => tilde_key(5, modifier),
        Key::PageDown => tilde_key(6, modifier),
        Key::F(n) => function_key(*n, modifier),
    }
}

fn encode_char(c: char, mods: Modifiers) -> Outbound {
    let mut bytes = if mods.ctrl {
        match c {
            'a'..='z' | 'A'..='Z' => vec![(c.to_ascii_lowercase() as u8) & 0x1f],
            ' ' | '@' | '2' => vec![0],
            '[' | '3' => vec![0x1b],
            '\\' | '4' => vec![0x1c],
            ']' | '5' => vec![0x1d],
            '^' | '6' => vec![0x1e],
            '_' | '/' | '7' => vec![0x1f],
            _ => c.to_string().into_bytes(),
        }
    } else {
        c.to_string().into_bytes()
    };
    if mods.alt {
        bytes.insert(0, 0x1b);
    }
    bytes
}

fn alt_prefixed(bytes: &[u8], mods: Modifiers) -> Outbound {
    let mut out = Vec::with_capacity(bytes.len() + 1);
    if mods.alt {
        out.push(0x1b);
    }
    out.extend_from_slice(bytes);
    out
}

fn cursor_key(letter: char, modifier: u8, app_cursor: bool) -> Outbound {
    if modifier > 1 {
        format!("\x1b[1;{modifier}{letter}").into_bytes()
    } else if app_cursor {
        format!("\x1bO{letter}").into_bytes()
    } else {
        format!("\x1b[{letter}").into_bytes()
    }
}

fn tilde_key(code: u8, modifier: u8) -> Outbound {
    if modifier > 1 {
        format!("\x1b[{code};{modifier}~").into_bytes()
    } else {
        format!("\x1b[{code}~").into_bytes()
    }
}

fn function_key(n: u8, modifier: u8) -> Outbound {
    match n {
        1..=4 if modifier == 1 => format!("\x1bO{}", char::from(b'P' + n - 1)).into_bytes(),
        1..=4 => format!("\x1b[1;{modifier}{}", char::from(b'P' + n - 1)).into_bytes(),
        5 => tilde_key(15, modifier),
        6..=10 => tilde_key(n + 11, modifier),
        11..=12 => tilde_key(n + 12, modifier),
        _ => Vec::new(),
    }
}

/// Newlines become CR like a typed Enter; in bracketed mode the text cannot end the bracket early.
pub(super) fn encode_paste(text: &str, bracketed: bool) -> Outbound {
    let text = text.replace("\r\n", "\r").replace('\n', "\r");
    if !bracketed {
        return text.into_bytes();
    }
    let inner = text.replace("\x1b[201~", "");
    format!("\x1b[200~{inner}\x1b[201~").into_bytes()
}

/// The xterm button number with modifier and motion bits.
fn button_code(button: MouseButton, action: MouseAction, mods: Modifiers) -> u32 {
    let base: u32 = match button {
        MouseButton::Left => 0,
        MouseButton::Middle => 1,
        MouseButton::Right => 2,
        MouseButton::None => 3,
        MouseButton::WheelUp => 64,
        MouseButton::WheelDown => 65,
        MouseButton::WheelLeft => 66,
        MouseButton::WheelRight => 67,
    };
    let modifiers = 4 * u32::from(mods.shift) + 8 * u32::from(mods.alt) + 16 * u32::from(mods.ctrl);
    let motion = if action == MouseAction::Move { 32 } else { 0 };
    base + modifiers + motion
}

pub(super) fn encode_mouse(
    modes: &Modes,
    button: MouseButton,
    action: MouseAction,
    at: GridPoint,
    mods: Modifiers,
) -> Option<Outbound> {
    let wanted = match (modes.mouse, action) {
        (MouseReporting::Off, _) => false,
        (_, MouseAction::Press | MouseAction::Release) => true,
        (MouseReporting::Drag, MouseAction::Move) => button != MouseButton::None,
        (MouseReporting::Motion, MouseAction::Move) => true,
        (MouseReporting::Click, MouseAction::Move) => false,
    };
    let row = u32::try_from(at.row).ok().filter(|_| wanted)?;
    let code = button_code(button, action, mods);
    let (x, y) = (u32::from(at.col) + 1, row + 1);
    if modes.sgr_mouse {
        let end = if action == MouseAction::Release {
            'm'
        } else {
            'M'
        };
        return Some(format!("\x1b[<{code};{x};{y}{end}").into_bytes());
    }
    let code = if action == MouseAction::Release {
        3
    } else {
        code
    };
    let byte = |v: u32| u8::try_from(32 + v).unwrap_or(u8::MAX);
    Some(vec![0x1b, b'[', b'M', byte(code), byte(x), byte(y)])
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Modifiers = Modifiers {
        shift: false,
        alt: false,
        ctrl: false,
        super_: false,
    };

    #[test]
    fn keys_follow_xterm() {
        let ctrl = Modifiers { ctrl: true, ..NONE };
        assert_eq!(encode_key(&Key::Char('o'), ctrl, false), b"\x0f");
        assert_eq!(
            encode_key(&Key::Char('x'), Modifiers { alt: true, ..NONE }, false),
            b"\x1bx"
        );
        assert_eq!(encode_key(&Key::Up, NONE, false), b"\x1b[A");
        assert_eq!(encode_key(&Key::Up, NONE, true), b"\x1bOA");
        assert_eq!(encode_key(&Key::Up, ctrl, true), b"\x1b[1;5A");
        assert_eq!(encode_key(&Key::F(1), NONE, false), b"\x1bOP");
        assert_eq!(encode_key(&Key::F(5), NONE, false), b"\x1b[15~");
        assert_eq!(encode_key(&Key::F(12), NONE, false), b"\x1b[24~");
        assert_eq!(encode_key(&Key::Enter, NONE, false), b"\r");
    }

    #[test]
    fn paste_and_mouse() {
        assert_eq!(encode_paste("a\nb", false), b"a\rb");
        assert_eq!(encode_paste("x\x1b[201~y", true), b"\x1b[200~xy\x1b[201~");
        let mut modes = Modes::default();
        let at = GridPoint { row: 2, col: 4 };
        assert!(encode_mouse(&modes, MouseButton::Left, MouseAction::Press, at, NONE).is_none());
        modes.mouse = MouseReporting::Click;
        modes.sgr_mouse = true;
        let press = encode_mouse(&modes, MouseButton::Left, MouseAction::Press, at, NONE);
        assert_eq!(press.unwrap(), b"\x1b[<0;5;3M");
        assert!(encode_mouse(&modes, MouseButton::Left, MouseAction::Move, at, NONE).is_none());
    }
}
