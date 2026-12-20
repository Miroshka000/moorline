//! Key notation of TUI buttons: words separated by spaces; `C-`, `M-`, `S-` prefixes; named
//! keys (`Esc`, `Enter`, `Tab`, `Space`, `BS`, `Del`, arrows, `Home`, `End`, `PgUp`, `PgDn`,
//! `F1`…`F12`); any other word is typed as text (`Esc :wq Enter`).

use moorline_api::term::{Key, Modifiers};
use moorline_api::{KError, KResult};

/// Parses key notation into keys with modifiers.
pub fn parse_keys(notation: &str) -> KResult<Vec<(Key, Modifiers)>> {
    let mut keys = Vec::new();
    for word in notation.split_whitespace() {
        let (mods, name) = split_modifiers(word);
        if let Some(key) = named_key(name)? {
            keys.push((key, mods));
        } else if mods != Modifiers::default() {
            let mut chars = name.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => keys.push((Key::Char(c), mods)),
                _ => {
                    return Err(KError::Invalid(format!(
                        "key `{word}`: a modifier needs one key"
                    )));
                }
            }
        } else {
            keys.extend(name.chars().map(|c| (Key::Char(c), mods)));
        }
    }
    if keys.is_empty() {
        return Err(KError::Invalid(format!(
            "keys `{notation}`: nothing to send"
        )));
    }
    Ok(keys)
}

fn split_modifiers(mut word: &str) -> (Modifiers, &str) {
    let mut mods = Modifiers::default();
    while word.len() > 2 {
        match &word[..2] {
            "C-" => mods.ctrl = true,
            "M-" => mods.alt = true,
            "S-" => mods.shift = true,
            _ => break,
        }
        word = &word[2..];
    }
    (mods, word)
}

fn named_key(name: &str) -> KResult<Option<Key>> {
    let key = match name {
        "Esc" | "Escape" => Key::Escape,
        "Enter" | "Ret" | "Return" => Key::Enter,
        "Tab" => Key::Tab,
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
        Ok(n @ 1..=12) => Ok(Some(Key::F(n))),
        _ => Err(KError::Invalid(format!(
            "key `{name}`: function keys are F1…F12"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notation_errors_are_invalid() {
        assert!(parse_keys("").is_err());
        assert!(parse_keys("F13").is_err());
        assert!(parse_keys("C-ab").is_err());
        assert_eq!(
            parse_keys("M-x").unwrap(),
            vec![(
                Key::Char('x'),
                Modifiers {
                    alt: true,
                    ..Modifiers::default()
                }
            )]
        );
    }
}
