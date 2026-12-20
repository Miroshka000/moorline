use super::canonical::{canonical_text, is_device_path};
use super::{LocalPath, MoorlinePaths};
use moorline_api::agent::{LocalEntry, LocalPathKind};
use moorline_api::{KError, KResult};
use std::path::{Path, PathBuf};

/// Everything inside the local folder `root`, canonical like it: what a recursive copy reads or
/// writes. Links (symlinks, junctions) are listed, not followed, as the transfer engine copies
/// them; a link into Moorline's folders is `Moorline` all the same. Unreadable folders are
/// skipped (the copy cannot read them either). More than `limit` entries is an error: the
/// policy must see all of them. Blocking: call it from `spawn_blocking`.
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
            let kind = kind_of(&item.path(), &path, file_type.is_symlink(), moorline);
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

/// Moorline's own file, a link into Moorline's folders or a link to a device; else regular.
fn kind_of(item: &Path, text: &str, is_link: bool, moorline: &MoorlinePaths) -> LocalPathKind {
    if moorline.contains(text) {
        return LocalPathKind::Moorline;
    }
    // A dangling link points nowhere: copying it copies nothing.
    let target = is_link.then(|| canonical_text(item)).flatten();
    match target {
        Some(target) if moorline.contains(&target) => LocalPathKind::Moorline,
        Some(target) if is_device_path(&target) => LocalPathKind::Special,
        _ => LocalPathKind::Regular,
    }
}
