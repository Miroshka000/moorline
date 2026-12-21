//! The services that stay on this machine: settings and TUI profiles from the config folder,
//! terminal models, the `~/.ssh/config` importer.

use crate::support::Rig;
use moorline_api::paths::{PROFILES_DIR_NAME, SETTINGS_FILE_NAME};
use moorline_api::settings::ThemeMode;
use moorline_api::term::TermSize;

const OWN_PROFILE: &str = r#"
name = "i1tool"

[matcher]
command = '^i1tool\b'

[[buttons]]
label = { en = "Quit", ru = "Выход" }
keys = "q"
"#;

#[tokio::test]
async fn settings_and_tui_profiles_come_from_the_config_folder() {
    let rig = Rig::new();
    let profiles = rig.config_dir().join(PROFILES_DIR_NAME);
    std::fs::create_dir_all(&profiles).unwrap();
    let settings_file = rig.config_dir().join(SETTINGS_FILE_NAME);
    std::fs::write(&settings_file, "theme = \"dark\"\n").unwrap();
    std::fs::write(profiles.join("i1tool.toml"), OWN_PROFILE).unwrap();
    std::fs::write(profiles.join("broken.toml"), "name = ").unwrap();

    let core = rig.open().await;
    assert_eq!(core.settings.get().theme, ThemeMode::Dark);
    let own = core
        .tui_profiles
        .active_profile(Some("i1tool --verbose"), "", true);
    assert_eq!(own.map(|p| p.name).as_deref(), Some("i1tool"));
    let nano = core
        .tui_profiles
        .active_profile(Some("nano notes.txt"), "", true);
    assert_eq!(nano.map(|p| p.name).as_deref(), Some("nano"));

    let mut settings = core.settings.get();
    settings.language = Some("ru".into());
    core.settings.update(settings).await.unwrap();
    let saved = std::fs::read_to_string(&settings_file).unwrap();
    assert!(saved.contains("language = \"ru\""), "{saved}");
}

#[tokio::test]
async fn terminals_are_real_emulators() {
    let (_rig, core) = Rig::unlocked().await;
    let size = TermSize {
        cols: 40,
        rows: 5,
        cell_width_px: 8,
        cell_height_px: 16,
    };
    let mut terminal = core.terminals.create(size, 100);
    // A colour, a cursor move and text: the fake terminal would not place the second word.
    let _no_reply = terminal.advance(b"\x1b[31mred\x1b[0m\x1b[3;5Hthere");
    let screen = terminal.text_in_rows(0, 4);
    let lines: Vec<&str> = screen.lines().collect();
    assert_eq!(
        lines.first().map(|l| l.trim_end()),
        Some("red"),
        "{screen:?}"
    );
    assert_eq!(
        lines.get(2).map(|l| l.trim_end()),
        Some("    there"),
        "{screen:?}"
    );
}

#[tokio::test]
async fn the_ssh_config_importer_reads_a_file() {
    let rig = Rig::new();
    let core = rig.open().await;
    std::fs::create_dir_all(rig.config_dir()).unwrap();
    let config = rig.config_dir().join("ssh_config");
    let text = "Host web\n  HostName 10.0.0.5\n  User deploy\n  Port 2200\n";
    std::fs::write(&config, text).unwrap();
    let preview = core.ssh_config.preview(&config).unwrap();
    let hosts: Vec<_> = preview
        .hosts
        .iter()
        .map(|h| {
            (
                h.label.as_str(),
                h.address.as_str(),
                h.username.as_str(),
                h.port,
            )
        })
        .collect();
    assert_eq!(hosts, [("web", "10.0.0.5", "deploy", 2200)]);
}
