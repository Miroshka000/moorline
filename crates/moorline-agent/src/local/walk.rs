use super::canonical::{canonical_text, is_device_path, is_inside};
use super::{LocalPath, MoorlinePaths};
use moorline_api::agent::{LocalEntry, LocalPathKind};
use moorline_api::{KError, KResult};
use std::path::{Path, PathBuf};

/// Everything inside the local folder `root`, canonical like it: what a recursive copy reads or
/// writes. Links (symlinks, junctions) are listed, not followed, as the transfer engine copies
/// them; a link into Moorline's folders is `Moorline` all the same, and a link out of the
/// folder is `Special` (it asks): should a copy ever follow it, what it reaches was never
/// checked. Unreadable folders are skipped (the copy cannot read them either). More than `limit`
/// entries is an error: the policy must see all of them. Blocking: call it from
/// `spawn_blocking`.
pub fn walk_local(
    root: &LocalPath,
    moorline: &MoorlinePaths,
    limit: usize,
) -> KResult<Vec<LocalEntry>> {
    let mut entries = Vec::new();
    let mut folders: Vec<(PathBuf, String)> = vec![(PathBuf::from(&root.path), root.path.clone())];
    while let Some((folder, text)) = folders.pop() {
        let Ok(listing) = std::fs::read_dir(&folder) else {
            continue;
        };
        for item in listing.flatten() {
            let name = item.file_name().to_string_lossy().into_owned();
            let path = format!("{}/{name}", text.trim_end_matches('/'));
            let Ok(file_type) = item.file_type() else {
                continue;
            };
            let kind = kind_of(
                &item.path(),
                &path,
                file_type.is_symlink(),
                &root.path,
                moorline,
            );
            if file_type.is_dir() && !file_type.is_symlink() {
                folders.push((item.path(), path.clone()));
            }
            entries.push(LocalEntry { path, kind });
            if entries.len() > limit {
                return Err(KError::Invalid(format!(
                    "the folder holds more than {limit} files and folders: copy smaller parts"
                )));
            }
        }
    }
    Ok(entries)
}

/// Moorline's own file or a link into Moorline's folders; a link to a device or out of `root`
/// is special; else regular.
fn kind_of(
    item: &Path,
    text: &str,
    is_link: bool,
    root: &str,
    moorline: &MoorlinePaths,
) -> LocalPathKind {
    if moorline.contains(text) {
        return LocalPathKind::Moorline;
    }
    if !is_link {
        return LocalPathKind::Regular;
    }
    // A dangling link points nowhere: copying it copies nothing.
    let Some(target) = canonical_text(item) else {
        return LocalPathKind::Regular;
    };
    if moorline.contains(&target) {
        LocalPathKind::Moorline
    } else if is_device_path(&target) || !is_inside(root, &target) {
        LocalPathKind::Special
    } else {
        LocalPathKind::Regular
    }
}
