//! Paths the agent may not canonicalize (UNC, device, stream, DOS names) and paths a copy will
//! create: their kind from their text, with Moorline's files recognised in any spelling.

use super::canonical::{kind_of_text, resolve, same_path_text, slashed};
use super::windows_path::{
    drive_path_of, has_dos_device, is_windows_special, special_names, windows_lexical,
};
use super::{LocalPath, MoorlinePaths};
use moorline_api::agent::LocalPathKind;
use std::path::Path;

/// Where a copy puts `rest` (a path below the copied folder, with names from the other side)
/// inside the canonical folder `root`. On Windows it is read the way Win32 will read it (`\`
/// separates, `..` climbs, trailing dots go); a stream, a DOS device name or a climb out of
/// `root` is special. From the text alone: nothing is resolved.
pub fn new_local_path(root: &str, rest: &str, moorline: &MoorlinePaths) -> LocalPath {
    let root = root.trim_end_matches('/');
    let path = format!("{root}{rest}");
    let normal = if cfg!(windows) && !is_windows_special(&path) {
        windows_lexical(Path::new(&path)).and_then(|p| slashed(&p).ok())
    } else if cfg!(windows) {
        None
    } else {
        Some(path.clone())
    };
    let Some(text) = normal else {
        return special_path(&path, moorline, Resolve::No);
    };
    let kind = match kind_of_text(&text, moorline) {
        LocalPathKind::Regular if !below(root, &text) => LocalPathKind::Special,
        kind => kind,
    };
    LocalPath {
        kind,
        path: text,
        is_dir: false,
    }
}

/// `path` is `root` (without its trailing `/`) or below it.
fn below(root: &str, path: &str) -> bool {
    path.get(..root.len())
        .is_some_and(|head| same_path_text(head, root))
        && path[root.len()..].starts_with('/')
}

/// Whether the file system may be asked about a path (blocking; never for a path a copy will
/// create, which is checked on the async side).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Resolve {
    Yes,
    No,
}

/// A path left as written (UNC, device, stream, DOS name, unresolvable): `Special`, unless it
/// reaches Moorline's files. Moorline wins: those are off limits by any spelling.
pub(super) fn special_path(path: &str, moorline: &MoorlinePaths, resolve: Resolve) -> LocalPath {
    let reaches_moorline = drive_path_of(path)
        .is_some_and(|drive| drive_in(&drive, moorline, resolve))
        || moorline.named_in(&special_names(path));
    LocalPath {
        path: path.replace('\\', "/"),
        kind: if reaches_moorline {
            LocalPathKind::Moorline
        } else {
            LocalPathKind::Special
        },
        is_dir: false,
    }
}

/// The drive path under a prefix or a stream is Moorline's, canonical or as written.
fn drive_in(drive: &str, moorline: &MoorlinePaths, may_resolve: Resolve) -> bool {
    let Some(lexical) = windows_lexical(Path::new(drive)) else {
        return false;
    };
    // Resolving opens every folder on the way: a DOS device name there would open the device.
    let canonical = if may_resolve == Resolve::No || has_dos_device(drive) {
        None
    } else {
        resolve(&lexical)
    };
    [canonical, Some(lexical)]
        .into_iter()
        .flatten()
        .filter_map(|path| slashed(&path).ok())
        .any(|text| moorline.contains(&text))
}
