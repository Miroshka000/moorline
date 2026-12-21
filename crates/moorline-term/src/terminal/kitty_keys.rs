//! The kitty keyboard protocol (<https://sw.kovidgoyal.net/kitty/keyboard-protocol/>) for the
//! keys the view sends. The view reports presses only, so event types never appear. Keys the
//! protocol leaves in their legacy form get `None` and go through wezterm's xterm encoder
//! (which also honours DECCKM); wezterm itself encodes this protocol only in its GUI.

use moorline_api::term::{Key, Modifiers};

const DISAMBIGUATE: u16 = 0b1;
const REPORT_ALTERNATE_KEYS: u16 = 0b100;
const REPORT_ALL_KEYS: u16 = 0b1000;
const REPORT_TEXT: u16 = 0b10000;
/// Kitty's code for F13; F14… follow.
const F13_CODE: u32 = 57376;

/// Bytes for `key` under the progressive-enhancement `flags`, `None` for the legacy form.
pub(super) fn encode(key: &Key, mods: Modifiers, flags: u16) -> Option<Vec<u8>> {
    let all = flags & REPORT_ALL_KEYS != 0;
    if flags & DISAMBIGUATE == 0 && !all {
        return None;
    }
    let modifier = modifier_param(mods);
    let encoded = match *key {
        Key::Char(c) => char_key(c, mods, flags)?,
        Key::Enter => text_key(13, modifier, all)?,
        Key::Tab => text_key(9, modifier, all)?,
        Key::Backspace => text_key(127, modifier, all)?,
        Key::Escape => csi_u("27", modifier, ""),
        Key::Insert => tilde(2, modifier),
        Key::Delete => tilde(3, modifier),
        Key::PageUp => tilde(5, modifier),
        Key::PageDown => tilde(6, modifier),
        Key::Up => letter('A', modifier, all)?,
        Key::Down => letter('B', modifier, all)?,
        Key::Right => letter('C', modifier, all)?,
        Key::Left => letter('D', modifier, all)?,
        Key::Home => letter('H', modifier, all)?,
        Key::End => letter('F', modifier, all)?,
        Key::F(n) => function(n, modifier, all)?,
    };
    Some(encoded.into_bytes())
}

/// 1 + shift 1, alt 2, ctrl 4, super 8.
fn modifier_param(mods: Modifiers) -> u8 {
    1 + u8::from(mods.shift)
        + 2 * u8::from(mods.alt)
        + 4 * u8::from(mods.ctrl)
        + 8 * u8::from(mods.super_)
}

/// A text key reports its unshifted code; Shift shows in the modifiers and, with alternate
/// keys, as the shifted code. Plain text stays text unless every key is reported.
fn char_key(c: char, mods: Modifiers, flags: u16) -> Option<String> {
    if c.is_control() {
        return None;
    }
    let shift = mods.shift || c.is_uppercase();
    let base = first(c.to_lowercase(), c);
    let shifted = shift.then(|| first(c.to_uppercase(), c));
    let generates_text = !mods.ctrl && !mods.alt && !mods.super_;
    if generates_text && flags & REPORT_ALL_KEYS == 0 {
        return None;
    }
    let mut code = u32::from(base).to_string();
    if flags & REPORT_ALTERNATE_KEYS != 0
        && let Some(shifted) = shifted.filter(|shifted| *shifted != base)
    {
        code.push(':');
        code.push_str(&u32::from(shifted).to_string());
    }
    let text = if generates_text && flags & REPORT_TEXT != 0 {
        u32::from(shifted.unwrap_or(base)).to_string()
    } else {
        String::new()
    };
    let modifier = modifier_param(Modifiers { shift, ..mods });
    Some(csi_u(&code, modifier, &text))
}

fn first(mut chars: impl Iterator<Item = char>, fallback: char) -> char {
    chars.next().unwrap_or(fallback)
}

/// Enter, Tab and Backspace keep their legacy bytes when nothing modifies them, so a shell
/// stays usable after an app crashed with the protocol on.
fn text_key(code: u32, modifier: u8, all: bool) -> Option<String> {
    (modifier > 1 || all).then(|| csi_u(&code.to_string(), modifier, ""))
}

fn csi_u(code: &str, modifier: u8, text: &str) -> String {
    match (modifier, text.is_empty()) {
        (1, true) => format!("\x1b[{code}u"),
        (_, true) => format!("\x1b[{code};{modifier}u"),
        (1, false) => format!("\x1b[{code};;{text}u"),
        (_, false) => format!("\x1b[{code};{modifier};{text}u"),
    }
}

fn tilde(code: u8, modifier: u8) -> String {
    if modifier > 1 {
        format!("\x1b[{code};{modifier}~")
    } else {
        format!("\x1b[{code}~")
    }
}

/// Arrows, Home and End: legacy (DECCKM-aware) when unmodified.
fn letter(letter: char, modifier: u8, all: bool) -> Option<String> {
    match (modifier, all) {
        (1, false) => None,
        (1, true) => Some(format!("\x1b[{letter}")),
        _ => Some(format!("\x1b[1;{modifier}{letter}")),
    }
}

fn function(n: u8, modifier: u8, all: bool) -> Option<String> {
    if modifier == 1 && !all && n <= 12 {
        return None;
    }
    let with_mods = |head: &str, tail: char| {
        if modifier > 1 {
            format!("\x1b[{head};{modifier}{tail}")
        } else {
            format!("\x1b[{head}{tail}")
        }
    };
    Some(match n {
        1 => with_mods("1", 'P'),
        2 => with_mods("1", 'Q'),
        3 => with_mods("13", '~'),
        4 => with_mods("1", 'S'),
        5 => with_mods("15", '~'),
        6..=10 => with_mods(&(n + 11).to_string(), '~'),
        11 | 12 => with_mods(&(n + 12).to_string(), '~'),
        13..=35 => csi_u(&(F13_CODE + u32::from(n - 13)).to_string(), modifier, ""),
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
