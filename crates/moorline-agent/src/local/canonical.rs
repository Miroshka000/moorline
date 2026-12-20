//! Canonical local paths: symlinks, junctions and `..` resolved, existing folders in their case
//! on disk, `/` separators. The policy matches this form and the transfer engine gets it, so what
//! was checked is what is copied.

use super::MoorlinePaths;
use super::windows_path::{is_windows_special, windows_lexical};
use moorline_api::agent::LocalPathKind;
use moorline_api::{KError, KResult};
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

/// Pseudo-file trees of Unix systems: devices, processes, kernel state.
const UNIX_DEVICE_ROOTS: &[&str] = &["/dev", "/proc", "/sys"];

/// A path on this machine as the policy sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalPath {
    /// Canonical, `/` separators; as given (slashed) for a `Special` path.
    pub path: String,
    pub kind: LocalPathKind,
    /// It exists and is a folder.
    pub is_dir: bool,
}

/// Canonicalizes a path an agent named. Relative paths are refused; `~` is the home folder.
/// UNC and device paths are never touched (that could reach the network): they are `Special`,
/// like a path that cannot be resolved. Blocking: call it from `spawn_blocking`.
pub fn canonicalize_local(raw: &str, moorline: &MoorlinePaths) -> KResult<LocalPath> {
    let expanded = expand_home(raw)?;
    if cfg!(windows) && is_windows_special(&expanded) {
        return Ok(special(&expanded));
    }
    let path = PathBuf::from(&expanded);
    if !path.is_absolute() {
        return Err(KError::Invalid(format!(
            "local path `{raw}` must be absolute"
        )));
    }
    let lexical = if cfg!(windows) {
        windows_lexical(&path)
    } else {
        Some(path)
    };
    let Some(canonical) = lexical.as_deref().and_then(resolve) else {
        return Ok(special(&expanded));
    };
    let text = slashed(&canonical)?;
    let is_dir = std::fs::metadata(&canonical).is_ok_and(|m| m.is_dir());
    Ok(LocalPath {
        kind: kind_of_text(&text, moorline),
        path: text,
        is_dir,
    })
}

/// The kind of a canonical path from its text alone: inside Moorline's folders, a device or
/// network path, or regular. For paths a copy will create.
pub fn kind_of_text(path: &str, moorline: &MoorlinePaths) -> LocalPathKind {
    if moorline.contains(path) {
        LocalPathKind::Moorline
    } else if is_device_path(path) {
        LocalPathKind::Special
    } else {
        LocalPathKind::Regular
    }
}

/// The canonical text of an existing path.
pub(super) fn canonical_text(path: &Path) -> Option<String> {
    std::fs::canonicalize(path)
        .ok()
        .and_then(|c| slashed(&c).ok())
}

/// The canonical form of `path` and, when that differs or the path does not exist, the form as
/// written with `/` separators.
pub fn canonical_or_lexical(path: &Path) -> Vec<String> {
    let mut forms: Vec<String> = canonical_text(path).into_iter().collect();
    let lexical = if cfg!(windows) {
        windows_lexical(path)
    } else {
        Some(path.to_path_buf())
    };
    if let Some(text) = lexical.and_then(|l| slashed(&l).ok())
        && !forms.iter().any(|f| same_path_text(f, &text))
    {
        forms.push(text);
    }
    forms
}

/// Paths compare without case where the file system ignores it (Windows, macOS).
pub fn same_path_text(a: &str, b: &str) -> bool {
    if cfg!(any(windows, target_os = "macos")) {
        a.eq_ignore_ascii_case(b) || a.to_lowercase() == b.to_lowercase()
    } else {
        a == b
    }
}

/// `path` is `dir` or below it (not merely a longer name: `moorline-old` is not in `moorline`).
pub(super) fn is_inside(dir: &str, path: &str) -> bool {
    if same_path_text(dir, path) {
        return true;
    }
    match (path.get(..dir.len()), path.get(dir.len()..)) {
        (Some(head), Some(rest)) => rest.starts_with('/') && same_path_text(dir, head),
        _ => false,
    }
}

/// The real path of the longest existing prefix of `path` plus the rest of it. `None` when
/// even that cannot be resolved (no such drive, no permission).
fn resolve(path: &Path) -> Option<PathBuf> {
    let components: Vec<Component> = path.components().collect();
    for split in (1..=components.len()).rev() {
        let prefix: PathBuf = components[..split].iter().collect();
        match std::fs::canonicalize(&prefix) {
            Ok(base) => return Some(append(base, &components[split..])),
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(_) => return None,
        }
    }
    None
}

/// `base` with `rest` appended, `.` and `..` applied by text (`..` stops at the root).
fn append(mut base: PathBuf, rest: &[Component]) -> PathBuf {
    for component in rest {
        match component {
            Component::Normal(name) => base.push(name),
            Component::ParentDir => {
                base.pop();
            }
            Component::CurDir | Component::RootDir | Component::Prefix(_) => {}
        }
    }
    base
}

/// `/`-separated text without the Windows verbatim prefix (`\\?\C:\x` → `C:/x`,
/// `\\?\UNC\server\share` → `//server/share`).
fn slashed(path: &Path) -> KResult<String> {
    let text = path
        .to_str()
        .ok_or_else(|| KError::Invalid("local path is not valid UTF-8".into()))?;
    let text = if let Some(unc) = text.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else {
        text.strip_prefix(r"\\?\").unwrap_or(text).to_owned()
    };
    Ok(text.replace('\\', "/"))
}

fn special(path: &str) -> LocalPath {
    LocalPath {
        path: path.replace('\\', "/"),
        kind: LocalPathKind::Special,
        is_dir: false,
    }
}

/// A device or kernel path on Unix, a network path on Windows.
pub(super) fn is_device_path(text: &str) -> bool {
    if cfg!(windows) {
        return text.starts_with("//");
    }
    UNIX_DEVICE_ROOTS
        .iter()
        .any(|root| text == *root || text.strip_prefix(root).is_some_and(|r| r.starts_with('/')))
}

/// `~` and `~/x` (or `~\x`) are in the home folder.
fn expand_home(raw: &str) -> KResult<String> {
    if raw.is_empty() || raw.contains('\0') {
        return Err(KError::Invalid("local path is empty or holds NUL".into()));
    }
    let rest = match raw.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with(['/', '\\']) => rest,
        _ => return Ok(raw.to_owned()),
    };
    let home = dirs::home_dir()
        .ok_or_else(|| KError::Invalid("there is no home folder to expand `~`".into()))?;
    let home = home
        .to_str()
        .ok_or_else(|| KError::Invalid("home folder is not valid UTF-8".into()))?;
    Ok(format!("{home}{rest}"))
}
