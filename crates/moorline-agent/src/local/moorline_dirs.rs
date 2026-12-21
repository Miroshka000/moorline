use super::canonical::{canonical_or_lexical, is_inside, same_path_text};
use moorline_api::paths::APP_DIR_NAME;
use std::path::{Path, PathBuf};

/// Name of the bridge binary that sits next to the app's executable.
const BRIDGE_BINARY: &str = "moorline-mcp";

/// Moorline's own files on this machine: the config, data and runtime folders and the
/// executables. Agents can never touch anything inside (`LocalPathKind::Moorline`).
#[derive(Debug, Clone, Default)]
pub struct MoorlinePaths {
    /// Canonical folders, `/` separators.
    dirs: Vec<String>,
    /// Canonical files, `/` separators.
    files: Vec<String>,
}

impl MoorlinePaths {
    /// The folders the app was given, the standard per-user folders with `moorline` in them
    /// (in case the app was given others), the bridge socket's folder, and the running
    /// executable with the bridge next to it.
    pub fn detect(config_dir: &Path, data_dir: &Path) -> Self {
        let standard = [
            dirs::config_dir(),
            dirs::config_local_dir(),
            dirs::data_dir(),
            dirs::data_local_dir(),
            dirs::runtime_dir(),
            dirs::cache_dir(),
            dirs::state_dir(),
        ];
        let mut dirs = vec![config_dir.to_path_buf(), data_dir.to_path_buf()];
        dirs.extend(
            standard
                .into_iter()
                .flatten()
                .map(|base| base.join(APP_DIR_NAME)),
        );
        dirs.extend(socket_dir_without_runtime_dir());
        let mut files = Vec::new();
        if let Ok(exe) = std::env::current_exe() {
            let bridge =
                exe.with_file_name(format!("{BRIDGE_BINARY}{}", std::env::consts::EXE_SUFFIX));
            files.extend([exe, bridge]);
        }
        Self::new(&dirs, &files)
    }

    /// Exactly these folders and files.
    pub fn new(dirs: &[PathBuf], files: &[PathBuf]) -> Self {
        Self {
            dirs: canonical_set(dirs),
            files: canonical_set(files),
        }
    }

    /// `path` (canonical, `/` separators) is one of Moorline's files or inside its folders.
    pub fn contains(&self, path: &str) -> bool {
        self.files.iter().any(|file| same_path_text(file, path))
            || self.dirs.iter().any(|dir| is_inside(dir, path))
    }

    /// The names of a path that cannot be resolved (`\\localhost\C$\…`, a volume path) hold
    /// one of Moorline's folders below some root, or end in one of its files.
    pub fn named_in(&self, names: &[String]) -> bool {
        self.dirs
            .iter()
            .any(|dir| holds_run(names, &rooted_names(dir), false))
            || self
                .files
                .iter()
                .any(|file| holds_run(names, &rooted_names(file), true))
    }
}

/// Where the bridge socket lives when `XDG_RUNTIME_DIR` is not set: `<temp>/moorline-<uid>`
/// (`moorline_api::ipc`). Otherwise it is in `dirs::runtime_dir()` or, on macOS,
/// `dirs::data_dir()`, both already covered; Windows uses a named pipe.
#[cfg(unix)]
fn socket_dir_without_runtime_dir() -> Option<PathBuf> {
    let uid = nix::unistd::getuid().as_raw();
    Some(std::env::temp_dir().join(format!("{APP_DIR_NAME}-{uid}")))
}

#[cfg(not(unix))]
fn socket_dir_without_runtime_dir() -> Option<PathBuf> {
    None
}

/// The names of a canonical path below its drive or root: `C:/a/b` → `a`, `b`.
fn rooted_names(path: &str) -> Vec<&str> {
    let below_root = match path.as_bytes() {
        [letter, b':', ..] if letter.is_ascii_alphabetic() => &path[2..],
        _ => path,
    };
    below_root
        .split('/')
        .filter(|name| !name.is_empty())
        .collect()
}

/// `run` is a stretch of consecutive `names` (the last ones when `at_end`).
fn holds_run(names: &[String], run: &[&str], at_end: bool) -> bool {
    if run.is_empty() || run.len() > names.len() {
        return false;
    }
    let same = |stretch: &[String]| stretch.iter().zip(run).all(|(a, b)| same_path_text(a, b));
    if at_end {
        same(&names[names.len() - run.len()..])
    } else {
        names.windows(run.len()).any(same)
    }
}

/// Every path in its canonical form and, when that differs, as written.
fn canonical_set(paths: &[PathBuf]) -> Vec<String> {
    let mut set: Vec<String> = Vec::new();
    for path in paths.iter().filter(|p| p.is_absolute()) {
        for form in canonical_or_lexical(path) {
            if !set.iter().any(|known| same_path_text(known, &form)) {
                set.push(form);
            }
        }
    }
    set
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inside_means_below_a_folder_not_a_name_prefix() {
        let dir = tempfile::tempdir().unwrap();
        let moorline = dir.path().join("moorline");
        std::fs::create_dir(&moorline).unwrap();
        let paths = MoorlinePaths::new(std::slice::from_ref(&moorline), &[]);
        let base = canonical_or_lexical(&moorline).remove(0);
        assert!(paths.contains(&base));
        assert!(paths.contains(&format!("{base}/vault.sqlite")));
        assert!(paths.contains(&format!("{base}/profiles/vim.toml")));
        assert!(!paths.contains(&format!("{base}-old/vault.sqlite")));
        assert!(!paths.contains(&base[..base.len() - 1]));
    }

    #[test]
    fn detect_covers_the_given_folders_and_the_executable() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        let paths = MoorlinePaths::detect(&config, &dir.path().join("data"));
        let config_text = canonical_or_lexical(&config).remove(0);
        assert!(paths.contains(&format!("{config_text}/agent.token")));
        let exe = std::env::current_exe().unwrap();
        let exe_text = canonical_or_lexical(&exe).remove(0);
        assert!(paths.contains(&exe_text));
    }

    #[cfg(unix)]
    #[test]
    fn the_socket_folder_without_a_runtime_dir_is_moorlines() {
        let dir = tempfile::tempdir().unwrap();
        let paths = MoorlinePaths::detect(&dir.path().join("config"), &dir.path().join("data"));
        let uid = nix::unistd::getuid().as_raw();
        let socket = std::env::temp_dir()
            .join(format!("{APP_DIR_NAME}-{uid}"))
            .join("agent.sock");
        assert!(paths.contains(&canonical_or_lexical(&socket).remove(0)));
        let other_user = std::env::temp_dir().join(format!("{APP_DIR_NAME}-{}", uid + 1));
        assert!(!paths.contains(&canonical_or_lexical(&other_user).remove(0)));
    }
}
