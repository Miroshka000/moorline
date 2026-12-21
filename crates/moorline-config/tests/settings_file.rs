//! `settings.toml` through `SettingsStore`: defaults, round trip, events, refused values, and a
//! hand-edited file.

use moorline_api::KError;
use moorline_api::event::CoreEvent;
use moorline_api::paths::SETTINGS_FILE_NAME;
use moorline_api::settings::{Density, Settings, SettingsStore, ThemeMode};
use moorline_config::SettingsFile;
use tokio::sync::broadcast;

async fn open(dir: &std::path::Path) -> (SettingsFile, broadcast::Receiver<CoreEvent>) {
    let (events, rx) = broadcast::channel(16);
    (SettingsFile::open(dir, events).await.unwrap(), rx)
}

fn custom() -> Settings {
    Settings {
        theme: ThemeMode::Dark,
        accent: Some("#2563eb".into()),
        density: Density::Compact,
        ui_font: Some("Inter".into()),
        terminal_font: "Iosevka".into(),
        terminal_font_size: 15.5,
        ligatures: false,
        language: Some("ru".into()),
        scrollback_lines: 20_000,
        transfer_parallel_files: 8,
        transfer_connections_per_host: 3,
    }
}

#[tokio::test]
async fn a_missing_file_means_the_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let (store, _) = open(dir.path()).await;
    assert_eq!(store.get(), Settings::default());
    assert!(!store.path().exists());
}

#[tokio::test]
async fn update_writes_announces_and_survives_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let config_dir = dir.path().join("moorline");
    let (store, mut rx) = open(&config_dir).await;
    store.update(custom()).await.unwrap();
    assert!(matches!(rx.try_recv(), Ok(CoreEvent::SettingsChanged)));
    assert_eq!(store.get(), custom());
    assert_eq!(store.path(), config_dir.join(SETTINGS_FILE_NAME));
    let text = std::fs::read_to_string(store.path()).unwrap();
    assert!(text.contains("theme = \"dark\""), "{text}");
    let files: Vec<_> = std::fs::read_dir(&config_dir).unwrap().collect();
    assert_eq!(files.len(), 1, "no temp file is left: {files:?}");

    let (again, _) = open(&config_dir).await;
    assert_eq!(again.get(), custom());
}

#[tokio::test]
async fn bad_values_are_refused_and_change_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (store, mut rx) = open(dir.path()).await;
    store.update(custom()).await.unwrap();
    let _ = rx.try_recv();
    let bad = Settings {
        terminal_font_size: f32::INFINITY,
        accent: Some("red".into()),
        ..custom()
    };
    let refused = store.update(bad).await;
    let Err(KError::Invalid(message)) = refused else {
        panic!("expected Invalid, got {refused:?}");
    };
    assert!(
        message.contains("terminal_font_size") && message.contains("accent"),
        "{message}"
    );
    assert_eq!(store.get(), custom());
    assert!(rx.try_recv().is_err(), "no event for a refused update");
    let (again, _) = open(dir.path()).await;
    assert_eq!(again.get(), custom());
}

#[tokio::test]
async fn a_hand_edited_file_keeps_its_good_values() {
    let dir = tempfile::tempdir().unwrap();
    let text = "theme = \"dark\"\nterminal_font_size = 500.0\nlanguage = \"ru\"\ndensity = \"huge\"\n\
                transfer_parallel_files = 6\n";
    std::fs::write(dir.path().join(SETTINGS_FILE_NAME), text).unwrap();
    let (store, _) = open(dir.path()).await;
    let expected = Settings {
        theme: ThemeMode::Dark,
        language: Some("ru".into()),
        transfer_parallel_files: 6,
        ..Settings::default()
    };
    assert_eq!(store.get(), expected);
}

#[tokio::test]
async fn a_file_that_is_not_toml_is_set_aside() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(SETTINGS_FILE_NAME);
    std::fs::write(&path, "theme = [dark").unwrap();
    let (store, _) = open(dir.path()).await;
    assert_eq!(store.get(), Settings::default());
    let kept = dir.path().join("settings.toml.broken");
    assert_eq!(std::fs::read_to_string(&kept).unwrap(), "theme = [dark");
    store.update(custom()).await.unwrap();
    assert!(kept.exists());
    let (again, _) = open(dir.path()).await;
    assert_eq!(again.get(), custom());
}
