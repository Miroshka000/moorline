use super::limits::{sanitize, settings_problems};
use crate::error::{CResult, ConfigError, blocking};
use async_trait::async_trait;
use moorline_api::KResult;
use moorline_api::event::CoreEvent;
use moorline_api::paths::SETTINGS_FILE_NAME;
use moorline_api::settings::{Settings, SettingsStore};
use std::path::{Path, PathBuf};
use std::sync::{PoisonError, RwLock};
use tokio::sync::broadcast;

/// `<config_dir>/settings.toml` as a [`SettingsStore`]. `get` answers from memory; `update`
/// checks the values, writes the file atomically (temp file + rename) and publishes
/// `SettingsChanged`.
pub struct SettingsFile {
    path: PathBuf,
    current: RwLock<Settings>,
    /// One writer at a time; held across the blocking write only.
    writing: tokio::sync::Mutex<()>,
    events: broadcast::Sender<CoreEvent>,
}

impl SettingsFile {
    /// Reads `<config_dir>/settings.toml` (normally `<config_dir>/moorline`). A missing file
    /// means the defaults; a value that does not parse or is out of range falls back to its
    /// default with a warning, keeping the rest.
    pub async fn open(
        config_dir: impl Into<PathBuf>,
        events: broadcast::Sender<CoreEvent>,
    ) -> KResult<Self> {
        let path = config_dir.into().join(SETTINGS_FILE_NAME);
        let read_path = path.clone();
        let settings = blocking(move || read(&read_path)).await?;
        Ok(Self {
            path,
            current: RwLock::new(settings),
            writing: tokio::sync::Mutex::new(()),
            events,
        })
    }

    /// The file this store reads and writes.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

#[async_trait]
impl SettingsStore for SettingsFile {
    fn get(&self) -> Settings {
        // Writes replace the whole value at once: a panic cannot leave it half-written.
        self.current
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    async fn update(&self, settings: Settings) -> KResult<()> {
        let problems = settings_problems(&settings);
        if !problems.is_empty() {
            return Err(ConfigError::Invalid(format!("settings: {}", problems.join("; "))).into());
        }
        let _one_writer = self.writing.lock().await;
        let (path, to_write) = (self.path.clone(), settings.clone());
        blocking(move || write(&path, &to_write)).await?;
        *self.current.write().unwrap_or_else(PoisonError::into_inner) = settings;
        // `send` fails only when nobody listens yet, which is normal.
        let _no_subscribers_is_fine = self.events.send(CoreEvent::SettingsChanged);
        Ok(())
    }
}

fn read(path: &Path) -> CResult<Settings> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Settings::default());
        }
        Err(error) => return Err(ConfigError::file(path, &error)),
    };
    let Some((parsed, unreadable)) = parse_lenient(&text) else {
        set_aside(path);
        return Ok(Settings::default());
    };
    let (settings, out_of_range) = sanitize(parsed);
    for field in unreadable.iter().map(String::as_str).chain(out_of_range) {
        tracing::warn!(file = %path.display(), field, "settings.toml: bad value, using the default");
    }
    Ok(settings)
}

/// How many set-aside copies are kept apart before the last name is reused.
const MAX_SET_ASIDE: u32 = 100;

/// Keeps a file that is not TOML as `settings.toml.broken` (`.broken.1`, `.broken.2`, … when
/// that is taken), so neither the next save nor a later broken file overwrites the user's text.
fn set_aside(path: &Path) {
    let aside = (0..MAX_SET_ASIDE)
        .map(|n| match n {
            0 => path.with_extension("toml.broken"),
            n => path.with_extension(format!("toml.broken.{n}")),
        })
        .find(|candidate| !candidate.exists())
        .unwrap_or_else(|| path.with_extension(format!("toml.broken.{MAX_SET_ASIDE}")));
    match std::fs::rename(path, &aside) {
        Ok(()) => {
            tracing::warn!(kept = %aside.display(), "settings.toml is not TOML: using the defaults")
        }
        Err(error) => {
            tracing::warn!(%error, "settings.toml is not TOML and could not be set aside")
        }
    }
}

/// Settings from TOML text, keeping every key that deserializes on its own, and the keys that
/// did not; `None` when the text is not TOML at all.
fn parse_lenient(text: &str) -> Option<(Settings, Vec<String>)> {
    let table: toml::Table = text.parse().ok()?;
    let mut accepted = toml::Table::new();
    let mut rejected = Vec::new();
    for (key, value) in table {
        let mut trial = accepted.clone();
        trial.insert(key.clone(), value.clone());
        if trial.try_into::<Settings>().is_ok() {
            accepted.insert(key, value);
        } else {
            rejected.push(key);
        }
    }
    let settings = accepted.try_into().unwrap_or_else(|error| {
        tracing::warn!(%error, "settings.toml: using the defaults");
        Settings::default()
    });
    Some((settings, rejected))
}

/// Writes next to the file, then renames over it, so a crash never leaves half a file.
fn write(path: &Path, settings: &Settings) -> CResult<()> {
    let text = toml::to_string_pretty(settings)
        .map_err(|e| ConfigError::Internal(format!("encoding settings: {e}")))?;
    let dir = path
        .parent()
        .ok_or_else(|| ConfigError::Internal("the settings file has no folder".into()))?;
    std::fs::create_dir_all(dir).map_err(|e| ConfigError::file(dir, &e))?;
    // Per process: another Moorline process writing at the same moment has its own temp file.
    let temp = path.with_extension(format!("toml.{}.tmp", std::process::id()));
    let written = std::fs::File::create(&temp).and_then(|mut file| {
        std::io::Write::write_all(&mut file, text.as_bytes())?;
        file.sync_all()
    });
    let replaced = written
        .map_err(|e| ConfigError::file(&temp, &e))
        .and_then(|()| std::fs::rename(&temp, path).map_err(|e| ConfigError::file(path, &e)));
    if replaced.is_err() {
        remove_temp(&temp);
    }
    replaced
}

/// Removes the temp file of a failed save: every failure would otherwise leave one behind.
fn remove_temp(temp: &Path) {
    match std::fs::remove_file(temp) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            tracing::warn!(%error, file = %temp.display(), "could not remove a temp file")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::settings::ThemeMode;

    #[test]
    fn a_bad_value_falls_back_alone() {
        let text =
            "theme = \"dark\"\nterminal_font_size = \"big\"\nlanguage = \"ru\"\naccent = 5\n";
        let (settings, mut rejected) = parse_lenient(text).unwrap();
        assert_eq!(settings.theme, ThemeMode::Dark);
        assert_eq!(settings.language.as_deref(), Some("ru"));
        let default_size = Settings::default().terminal_font_size;
        assert_eq!(settings.terminal_font_size, default_size);
        rejected.sort();
        assert_eq!(rejected, ["accent", "terminal_font_size"]);
    }

    #[test]
    fn a_failed_save_leaves_no_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(SETTINGS_FILE_NAME);
        // A folder in the file's place: the rename over it fails on every OS.
        std::fs::create_dir(&path).unwrap();
        assert!(write(&path, &Settings::default()).is_err());
        let left: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(left, [std::ffi::OsString::from(SETTINGS_FILE_NAME)]);
    }

    #[test]
    fn every_broken_file_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(SETTINGS_FILE_NAME);
        for text in ["first [broken", "second [broken"] {
            std::fs::write(&path, text).unwrap();
            assert_eq!(read(&path).unwrap(), Settings::default());
            assert!(!path.exists());
        }
        let first = std::fs::read_to_string(path.with_extension("toml.broken")).unwrap();
        let second = std::fs::read_to_string(path.with_extension("toml.broken.1")).unwrap();
        assert_eq!(
            (first.as_str(), second.as_str()),
            ("first [broken", "second [broken")
        );
    }

    #[test]
    fn text_that_is_not_toml_is_refused() {
        assert!(parse_lenient("this is [not toml").is_none());
    }

    #[test]
    fn unknown_keys_are_ignored() {
        let (settings, rejected) = parse_lenient("future_option = 1\ntheme = \"light\"\n").unwrap();
        assert_eq!(settings.theme, ThemeMode::Light);
        assert!(rejected.is_empty());
    }
}
