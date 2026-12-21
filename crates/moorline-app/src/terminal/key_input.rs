use gpui::Keystroke;
use moorline_api::term::{Key, Modifiers};

/// A gpui keystroke as the terminal model's key, `None` for keys the terminal does not take
/// (bare modifiers, media keys).
pub fn terminal_key(keystroke: &Keystroke) -> Option<(Key, Modifiers)> {
    let modifiers = Modifiers {
        shift: keystroke.modifiers.shift,
        alt: keystroke.modifiers.alt,
        ctrl: keystroke.modifiers.control,
        super_: keystroke.modifiers.platform,
    };
    let key = match keystroke.key.as_str() {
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
        "space" => Key::Char(' '),
        name => function_key(name).or_else(|| character(keystroke))?,
    };
    Some((key, modifiers))
}

fn function_key(name: &str) -> Option<Key> {
    let number: u8 = name.strip_prefix('f')?.parse().ok()?;
    (1..=24).contains(&number).then_some(Key::F(number))
}

/// The character the key types; with Ctrl or Alt the key's own letter, so the model can
/// encode `C-c` and `M-x`.
fn character(keystroke: &Keystroke) -> Option<Key> {
    let typed = keystroke
        .key_char
        .as_deref()
        .filter(|_| !keystroke.modifiers.control && !keystroke.modifiers.alt);
    let mut chars = typed.unwrap_or(keystroke.key.as_str()).chars();
    let ch = chars.next()?;
    chars.next().is_none().then_some(Key::Char(ch))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(text: &'static str) -> Option<(Key, Modifiers)> {
        Keystroke::parse(text).ok().as_ref().and_then(terminal_key)
    }

    #[test]
    fn named_keys_map_to_terminal_keys() {
        assert_eq!(key("enter").map(|k| k.0), Some(Key::Enter));
        assert_eq!(key("up").map(|k| k.0), Some(Key::Up));
        assert_eq!(key("f5").map(|k| k.0), Some(Key::F(5)));
        assert_eq!(key("space").map(|k| k.0), Some(Key::Char(' ')));
    }

    #[test]
    fn control_letters_keep_the_letter_and_the_modifier() {
        let (key, mods) = key("ctrl-c").unwrap_or((Key::Escape, Modifiers::default()));
        assert_eq!(key, Key::Char('c'));
        assert!(mods.ctrl);
    }

    #[test]
    fn plain_letters_are_characters() {
        assert_eq!(key("a").map(|k| k.0), Some(Key::Char('a')));
        assert_eq!(key("shift").map(|k| k.0), None);
    }
}
