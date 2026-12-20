//! gpui keystrokes in terminal terms: which keys the model encodes now and which arrive as
//! text through the input handler (layouts, dead keys, IME).

use gpui::Keystroke;
use moorline_api::term::{Key, Modifiers};

/// How a key press reaches the shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum KeyInput {
    /// Encode with `TerminalModel::encode_key` and send now.
    Encoded(Key, Modifiers),
    /// Printable text: the platform delivers it through the input handler.
    Text,
    /// Not for the terminal (platform shortcuts, lone modifiers): let it bubble to the app.
    Ignore,
}

/// Highest function key the terminal encodes.
const MAX_FUNCTION_KEY: u8 = 24;

/// Classifies `keystroke`. `alt_is_meta`: Alt sends ESC-prefixed keys (Windows, Linux) rather
/// than the characters Option types on macOS.
pub(crate) fn classify(keystroke: &Keystroke, alt_is_meta: bool) -> KeyInput {
    let gpui_mods = &keystroke.modifiers;
    if gpui_mods.platform {
        return KeyInput::Ignore;
    }
    let mods = Modifiers {
        shift: gpui_mods.shift,
        alt: gpui_mods.alt,
        ctrl: gpui_mods.control,
        super_: false,
    };
    if let Some(key) = named_key(&keystroke.key) {
        return KeyInput::Encoded(key, mods);
    }
    let Some(base) = single_char(&keystroke.key) else {
        return KeyInput::Ignore;
    };
    let typed = keystroke.key_char.as_deref().and_then(single_char);
    let meta = mods.alt && alt_is_meta;
    if !mods.ctrl && !meta {
        return KeyInput::Text;
    }
    // Option on macOS (Alt not meta) types characters of its own; so does AltGr (Ctrl+Alt) on
    // Windows, which reports the character it produced.
    if typed.is_some_and(|c| c != base && !c.eq_ignore_ascii_case(&base)) && mods.alt {
        return KeyInput::Text;
    }
    let c = match typed {
        Some(c) if !c.is_control() => c,
        _ if mods.shift => base.to_ascii_uppercase(),
        _ => base,
    };
    KeyInput::Encoded(Key::Char(c), mods)
}

/// Keys with names; `space` alone is text, so it maps here only through [`classify`]'s char path.
fn named_key(key: &str) -> Option<Key> {
    Some(match key {
        "enter" => Key::Enter,
        "tab" => Key::Tab,
        "backspace" => Key::Backspace,
        "escape" => Key::Escape,
        "delete" => Key::Delete,
        "insert" => Key::Insert,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" => Key::PageUp,
        "pagedown" => Key::PageDown,
        "up" => Key::Up,
        "down" => Key::Down,
        "left" => Key::Left,
        "right" => Key::Right,
        _ => return function_key(key),
    })
}

fn function_key(key: &str) -> Option<Key> {
    let n: u8 = key.strip_prefix('f')?.parse().ok()?;
    (1..=MAX_FUNCTION_KEY).contains(&n).then_some(Key::F(n))
}

fn single_char(text: &str) -> Option<char> {
    if text == "space" {
        return Some(' ');
    }
    let mut chars = text.chars();
    let c = chars.next()?;
    chars.next().is_none().then_some(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stroke(source: &'static str) -> Keystroke {
        Keystroke::parse(source).unwrap()
    }

    fn mods(ctrl: bool, alt: bool, shift: bool) -> Modifiers {
        Modifiers {
            shift,
            alt,
            ctrl,
            super_: false,
        }
    }

    #[test]
    fn named_keys_are_encoded_with_their_modifiers() {
        assert_eq!(
            classify(&stroke("enter"), true),
            KeyInput::Encoded(Key::Enter, mods(false, false, false))
        );
        assert_eq!(
            classify(&stroke("shift-tab"), true),
            KeyInput::Encoded(Key::Tab, mods(false, false, true))
        );
        assert_eq!(
            classify(&stroke("ctrl-left"), true),
            KeyInput::Encoded(Key::Left, mods(true, false, false))
        );
        assert_eq!(
            classify(&stroke("f12"), true),
            KeyInput::Encoded(Key::F(12), mods(false, false, false))
        );
        assert_eq!(classify(&stroke("f25"), true), KeyInput::Ignore);
    }

    #[test]
    fn ctrl_and_meta_letters_are_encoded() {
        assert_eq!(
            classify(&stroke("ctrl-c"), true),
            KeyInput::Encoded(Key::Char('c'), mods(true, false, false))
        );
        assert_eq!(
            classify(&stroke("alt-b"), true),
            KeyInput::Encoded(Key::Char('b'), mods(false, true, false))
        );
        assert_eq!(
            classify(&stroke("alt-shift-b"), true),
            KeyInput::Encoded(Key::Char('B'), mods(false, true, true))
        );
        assert_eq!(
            classify(&stroke("ctrl-space"), true),
            KeyInput::Encoded(Key::Char(' '), mods(true, false, false))
        );
    }

    #[test]
    fn printable_keys_go_through_text_input() {
        assert_eq!(classify(&stroke("a"), true), KeyInput::Text);
        assert_eq!(classify(&stroke("shift-a->A"), true), KeyInput::Text);
        assert_eq!(classify(&stroke("space"), true), KeyInput::Text);
        // Option on macOS types a character of its own.
        assert_eq!(classify(&stroke("alt-s->ß"), false), KeyInput::Text);
        // AltGr on Windows reports Ctrl+Alt plus the produced character.
        assert_eq!(classify(&stroke("ctrl-alt-q->@"), true), KeyInput::Text);
    }

    #[test]
    fn platform_shortcuts_and_modifiers_bubble() {
        assert_eq!(classify(&stroke("cmd-c"), true), KeyInput::Ignore);
        assert_eq!(classify(&stroke("shift"), true), KeyInput::Ignore);
    }
}
