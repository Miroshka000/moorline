use super::builtin::BUILTIN_PROFILES;
use super::error::ProfileError;
use super::notation::parse_keys;
use super::problem::ProfileProblem;
use super::profile_file::Profile;
use moorline_api::KResult;
use moorline_api::term::{Outbound, TerminalModel, TuiButton, TuiProfile, TuiProfiles};
use std::path::{Path, PathBuf};

/// Extension of profile files.
const PROFILE_EXTENSION: &str = "toml";
/// Largest profile file read; a profile is a few hundred bytes.
const MAX_PROFILE_BYTES: u64 = 256 * 1024;

fn read_profile(path: &Path) -> Result<String, ProfileError> {
    if std::fs::metadata(path)?.len() > MAX_PROFILE_BYTES {
        return Err(ProfileError::TooLarge {
            limit: MAX_PROFILE_BYTES,
        });
    }
    Ok(std::fs::read_to_string(path)?)
}

/// [`TuiProfiles`]: the built-in profiles (`profiles/*.toml` of this crate) and the user's own
/// (`*.toml` in one folder). A user profile named like a built-in replaces it, and user
/// profiles are tried first. Labels follow the UI language (`rust_i18n::locale()`).
#[derive(Debug)]
pub struct TuiProfileSet {
    profiles: Vec<Profile>,
    problems: Vec<ProfileProblem>,
}

impl TuiProfileSet {
    /// The built-in profiles alone.
    pub fn builtin() -> Self {
        Self::load_from(None)
    }

    /// Built-ins plus every `*.toml` file in `user_dir` (a missing folder is fine). Files that
    /// do not parse are skipped and listed in [`Self::problems`]. Reads files: call it off the
    /// UI thread.
    pub fn load(user_dir: &Path) -> Self {
        Self::load_from(Some(user_dir))
    }

    /// What was wrong with the files read, for the settings screen.
    pub fn problems(&self) -> &[ProfileProblem] {
        &self.problems
    }

    fn load_from(user_dir: Option<&Path>) -> Self {
        let mut set = Self {
            profiles: Vec::new(),
            problems: Vec::new(),
        };
        if let Some(dir) = user_dir {
            for (file, text) in set.read_dir(dir) {
                set.add(file, &text);
            }
        }
        for (name, text) in BUILTIN_PROFILES {
            set.add(PathBuf::from(format!("<built-in>/{name}")), text);
        }
        set
    }

    fn read_dir(&mut self, dir: &Path) -> Vec<(PathBuf, String)> {
        let entries = match std::fs::read_dir(dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
            Err(error) => {
                self.problems.push(ProfileProblem::new(dir, error));
                return Vec::new();
            }
        };
        let mut paths = Vec::new();
        for entry in entries {
            match entry {
                Ok(entry) => paths.push(entry.path()),
                Err(error) => self.problems.push(ProfileProblem::new(dir, error)),
            }
        }
        paths.retain(|path| path.extension().is_some_and(|ext| ext == PROFILE_EXTENSION));
        paths.sort();
        let mut files = Vec::new();
        for path in paths {
            match read_profile(&path) {
                Ok(text) => files.push((path, text)),
                Err(error) => self.problems.push(ProfileProblem::new(&path, error)),
            }
        }
        files
    }

    /// Adds a profile unless one of that name came first (user files come before built-ins).
    fn add(&mut self, file: PathBuf, text: &str) {
        let (profile, problems) = match Profile::parse(text) {
            Ok(parsed) => parsed,
            Err(error) => {
                self.problems.push(ProfileProblem::new(&file, error));
                return;
            }
        };
        for problem in problems {
            self.problems.push(ProfileProblem::new(&file, problem));
        }
        let taken = self.profiles.iter().any(|known| known.name == profile.name);
        if taken && !file.starts_with("<built-in>") {
            let duplicate = ProfileError::Duplicate(profile.name.clone());
            self.problems.push(ProfileProblem::new(&file, duplicate));
        }
        if !taken {
            self.profiles.push(profile);
        }
    }
}

impl TuiProfiles for TuiProfileSet {
    /// A profile whose command pattern matches wins over one that matches only the title.
    fn active_profile(
        &self,
        command: Option<&str>,
        title: &str,
        alt_screen: bool,
    ) -> Option<TuiProfile> {
        let candidates = || {
            self.profiles
                .iter()
                .filter(move |profile| profile.matcher.applies(alt_screen))
        };
        let by_command =
            command.and_then(|command| candidates().find(|p| p.matcher.matches_command(command)));
        let profile =
            by_command.or_else(|| candidates().find(|p| p.matcher.matches_title(title)))?;
        Some(profile.to_api(&rust_i18n::locale()))
    }

    fn problems(&self) -> Vec<String> {
        TuiProfileSet::problems(self)
            .iter()
            .map(|problem| format!("{}: {}", problem.file.display(), problem.message))
            .collect()
    }

    fn encode_button(&self, model: &dyn TerminalModel, button: &TuiButton) -> KResult<Outbound> {
        let keys = parse_keys(&button.keys)?;
        Ok(keys
            .iter()
            .flat_map(|(key, mods)| model.encode_key(key, *mods))
            .collect())
    }
}
