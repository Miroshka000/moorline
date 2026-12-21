use super::TuiProfileSet;
use crate::WeztermTerminal;
use moorline_api::term::{TermSize, TuiButton, TuiProfile, TuiProfiles};
use std::fs;

const SIZE: TermSize = TermSize {
    cols: 80,
    rows: 24,
    cell_width_px: 8,
    cell_height_px: 16,
};

fn button<'a>(profile: &'a TuiProfile, keys: &str) -> &'a TuiButton {
    profile
        .buttons
        .iter()
        .find(|button| button.keys == keys)
        .unwrap()
}

#[test]
fn builtin_profiles_load_and_match_their_programs() {
    let set = TuiProfileSet::builtin();
    assert!(set.problems().is_empty(), "{:?}", set.problems());
    let cases = [
        ("nano /etc/hosts", "nano"),
        ("sudo -u www-data nano index.html", "nano"),
        ("vim x", "vim"),
        ("nvim", "vim"),
        ("htop -d 5", "htop"),
        ("btop", "btop"),
        ("busybox vi /etc/os-release", "vim"),
        ("man ls", "less"),
        ("less /var/log/app/app.log", "less"),
        ("mc", "mc"),
        ("tmux attach", "tmux"),
    ];
    for (command, name) in cases {
        let profile = set.active_profile(Some(command), "", true);
        assert_eq!(profile.map(|p| p.name).as_deref(), Some(name), "{command}");
    }
    assert!(set.active_profile(Some("cat x"), "", true).is_none());
    let top = set.active_profile(Some("top -d 1"), "", false);
    assert_eq!(
        top.map(|p| p.name).as_deref(),
        Some("top"),
        "procps top draws on the primary screen"
    );
}

#[test]
fn nano_activates_by_command_and_save_sends_ctrl_o() {
    let set = TuiProfileSet::builtin();
    assert!(
        set.active_profile(Some("nano /etc/hosts"), "", false)
            .is_none(),
        "only on the alternate screen"
    );
    let nano = set
        .active_profile(Some("nano /etc/hosts"), "", true)
        .unwrap();
    let terminal = WeztermTerminal::new(SIZE, 100);
    let save = button(&nano, "C-o");
    assert!(!save.label.is_empty());
    assert_eq!(set.encode_button(&terminal, save).unwrap(), b"\x0f");
}

#[test]
fn a_title_matches_when_no_command_does() {
    let set = TuiProfileSet::builtin();
    let vim = set
        .active_profile(None, "hosts (/etc) - VIM", true)
        .unwrap();
    assert_eq!(vim.name, "vim");
    let terminal = WeztermTerminal::new(SIZE, 100);
    let wq = button(&vim, "Esc :wq Enter");
    assert_eq!(set.encode_button(&terminal, wq).unwrap(), b"\x1b:wq\r");
    let less = set.active_profile(Some("less x"), "x - VIM", true).unwrap();
    assert_eq!(less.name, "less", "the command wins over the title");
}

#[test]
fn user_profiles_replace_builtins_and_broken_files_are_listed() {
    let dir = tempfile::tempdir().unwrap();
    let mine = "name = \"nano\"\n[matcher]\ncommand = '^nano\\b'\n\
                [[buttons]]\nlabel = \"Write\"\nkeys = \"C-s\"\n";
    fs::write(dir.path().join("my-nano.toml"), mine).unwrap();
    fs::write(dir.path().join("broken.toml"), "name = ").unwrap();
    fs::write(dir.path().join("notes.txt"), "not a profile").unwrap();
    let set = TuiProfileSet::load(dir.path());
    let nano = set.active_profile(Some("nano x"), "", true).unwrap();
    assert_eq!(nano.buttons.len(), 1);
    assert_eq!(nano.buttons[0].label, "Write");
    assert_eq!(set.problems().len(), 1, "{:?}", set.problems());
    assert!(set.problems()[0].file.ends_with("broken.toml"));
    let shown = TuiProfiles::problems(&set);
    assert!(shown[0].contains("broken.toml: "), "{shown:?}");
    let missing = TuiProfileSet::load(&dir.path().join("missing"));
    assert!(missing.problems().is_empty());
    assert!(missing.active_profile(Some("htop"), "", true).is_some());
}

#[test]
fn a_button_with_bad_keys_is_an_error() {
    let set = TuiProfileSet::builtin();
    let terminal = WeztermTerminal::new(SIZE, 100);
    let bad = TuiButton {
        label: "x".into(),
        keys: "C-ab".into(),
        icon: None,
        secondary: false,
    };
    assert!(set.encode_button(&terminal, &bad).is_err());
}

#[test]
fn an_oversized_profile_file_is_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let huge = format!("name = \"x\"\n# {}\n", "x".repeat(300 * 1024));
    fs::write(dir.path().join("huge.toml"), huge).unwrap();
    let set = TuiProfileSet::load(dir.path());
    assert_eq!(set.problems().len(), 1);
    assert!(set.problems()[0].message.contains("larger than"));
}
