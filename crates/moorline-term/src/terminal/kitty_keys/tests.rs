use super::*;

const NONE: Modifiers = Modifiers {
    shift: false,
    alt: false,
    ctrl: false,
    super_: false,
};

fn text(key: Key, mods: Modifiers, flags: u16) -> Option<String> {
    encode(&key, mods, flags).map(|bytes| String::from_utf8(bytes).unwrap())
}

#[test]
fn disambiguate_encodes_escape_and_modified_keys() {
    let ctrl = Modifiers { ctrl: true, ..NONE };
    let shift = Modifiers {
        shift: true,
        ..NONE
    };
    assert_eq!(text(Key::Escape, NONE, 1).as_deref(), Some("\x1b[27u"));
    assert_eq!(text(Key::Char('c'), ctrl, 1).as_deref(), Some("\x1b[99;5u"));
    assert_eq!(
        text(Key::Char('a'), Modifiers { alt: true, ..NONE }, 1).as_deref(),
        Some("\x1b[97;3u")
    );
    assert_eq!(text(Key::Enter, shift, 1).as_deref(), Some("\x1b[13;2u"));
    assert_eq!(text(Key::Up, ctrl, 1).as_deref(), Some("\x1b[1;5A"));
    assert_eq!(text(Key::Delete, NONE, 1).as_deref(), Some("\x1b[3~"));
    assert_eq!(text(Key::F(3), shift, 1).as_deref(), Some("\x1b[13;2~"));
    assert_eq!(text(Key::F(13), NONE, 1).as_deref(), Some("\x1b[57376u"));
}

#[test]
fn legacy_keys_stay_legacy_until_every_key_is_reported() {
    for key in [
        Key::Char('a'),
        Key::Enter,
        Key::Tab,
        Key::Backspace,
        Key::Up,
        Key::F(1),
    ] {
        assert_eq!(text(key.clone(), NONE, 1), None, "{key:?}");
    }
    assert_eq!(text(Key::Char('A'), NONE, 1), None);
    assert_eq!(text(Key::Enter, NONE, 8).as_deref(), Some("\x1b[13u"));
    assert_eq!(text(Key::Char('a'), NONE, 8).as_deref(), Some("\x1b[97u"));
    assert_eq!(
        text(Key::Char('A'), NONE, 8 | 4).as_deref(),
        Some("\x1b[97:65;2u")
    );
    assert_eq!(
        text(Key::Char('a'), NONE, 8 | 16).as_deref(),
        Some("\x1b[97;;97u")
    );
    assert_eq!(text(Key::Up, NONE, 8).as_deref(), Some("\x1b[A"));
    assert_eq!(
        text(Key::Char('x'), NONE, 2),
        None,
        "event types alone change nothing"
    );
}
