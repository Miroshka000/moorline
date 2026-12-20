//! Key notation of TUI buttons: words separated by spaces. Prefixes `C-`, `M-` (or `A-`) and
//! `S-` add Ctrl, Alt and Shift to one key; named keys are `Esc`, `Enter`, `Tab`, `Space`,
//! `BS`, `Del`, `Ins`, `Up`, `Down`, `Left`, `Right`, `Home`, `End`, `PgUp`, `PgDn` and
//! `F1`…`F24`; any other word is typed as text: `Esc :wq Enter`.

use moorline_api::term::{Key, Modifiers};
use moorline_api::{KError, KResult};

const MAX_FUNCTION_KEY: u8 = 24;

/// Parses key notation into keys with modifiers.
pub fn parse_keys(notation: &str) -> KResult<Vec<(Key, Modifiers)>> {
    let mut keys = Vec::new();
    for word in notation.split_whitespace() {
        parse_word(word, &mut keys)?;
    }
    if keys.is_empty() {
        return Err(KError::Invalid(format!(
            "keys `{notation}`: nothing to send"
        )));
    }
    Ok(keys)
}

fn parse_word(word: &str, keys: &mut Vec<(Key, Modifiers)>) -> KResult<()> {
    let (mods, name) = split_modifiers(word);
    if let Some(key) = named_key(name)? {
        keys.push((key, mods));
        return Ok(());
    }
    if mods == Modifiers::default() {
        keys.extend(name.chars().map(|c| (Key::Char(c), mods)));
        return Ok(());
    }
    let mut chars = name.chars();
    match (chars.next(), chars.next()) {
        // Ctrl is case-blind on a terminal: `C-O` is `C-o`, Shift has to be explicit.
        (Some(c), None) if mods.ctrl => keys.push((Key::Char(c.to_ascii_lowercase()), mods)),
        (Some(c), None) => keys.push((Key::Char(c), mods)),
        _ => {
            return Err(KError::Invalid(format!(
                "key `{word}`: a modifier takes one key"
            )));
        }
    }
    Ok(())
}

fn split_modifiers(mut word: &str) -> (Modifiers, &str) {
    let mut mods = Modifiers::default();
    // A prefix needs a key after it: a lone `C-` is text.
    while word.len() > 2 && word.as_bytes()[1] == b'-' {
        match word.as_bytes()[0] {
            b'C' => mods.ctrl = true,
            b'M' | b'A' => mods.alt = true,
            b'S' => mods.shift = true,
            _ => break,
        }
        word = &word[2..];
    }
    (mods, word)
}

fn named_key(name: &str) -> KResult<Option<Key>> {
    let key = match name {
        "Esc" | "Escape" => Key::Escape,
        "Enter" | "Return" | "Ret" | "RET" => Key::Enter,
        "Tab" | "TAB" => Key::Tab,
        "Space" | "SPC" => Key::Char(' '),
        "BS" | "Backspace" => Key::Backspace,
        "Del" | "Delete" => Key::Delete,
        "Ins" | "Insert" => Key::Insert,
        "Up" => Key::Up,
        "Down" => Key::Down,
        "Left" => Key::Left,
        "Right" => Key::Right,
        "Home" => Key::Home,
        "End" => Key::End,
        "PgUp" | "PageUp" => Key::PageUp,
        "PgDn" | "PageDown" => Key::PageDown,
        _ => return function_key(name),
    };
    Ok(Some(key))
}

fn function_key(name: &str) -> KResult<Option<Key>> {
    let Some(number) = name
        .strip_prefix('F')
        .filter(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
    else {
        return Ok(None);
    };
    match number.parse::<u8>() {
        Ok(n @ 1..=MAX_FUNCTION_KEY) => Ok(Some(Key::F(n))),
        _ => Err(KError::Invalid(format!(
            "key `{name}`: function keys are F1…F{MAX_FUNCTION_KEY}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mods(ctrl: bool, alt: bool, shift: bool) -> Modifiers {
        Modifiers {
            ctrl,
            alt,
            shift,
            super_: false,
        }
    }

    #[test]
    fn words_become_keys() {
        let none = Modifiers::default();
        assert_eq!(
            parse_keys("Esc :wq Enter").unwrap(),
            vec![
                (Key::Escape, none),
                (Key::Char(':'), none),
                (Key::Char('w'), none),
                (Key::Char('q'), none),
                (Key::Enter, none),
            ]
        );
        assert_eq!(
            parse_keys("C-O").unwrap(),
            vec![(Key::Char('o'), mods(true, false, false))]
        );
        assert_eq!(
            parse_keys("C-M-x S-Tab F12").unwrap(),
            vec![
                (Key::Char('x'), mods(true, true, false)),
                (Key::Tab, mods(false, false, true)),
                (Key::F(12), none),
            ]
        );
        assert_eq!(
            parse_keys("C-b \"").unwrap()[1],
            (Key::Char('"'), none),
            "punctuation is typed"
        );
        assert_eq!(parse_keys("C-").unwrap().len(), 2, "a lone prefix is text");
    }

    #[test]
    fn bad_notation_is_invalid() {
        for notation in ["", "   ", "F0", "F25", "C-ab", "M-Foo"] {
            assert!(
                matches!(parse_keys(notation), Err(KError::Invalid(_))),
                "{notation:?}"
            );
        }
    }
}
