//! Conflict policies: what happens when something is already where a file or link should go.
//! Folders always merge; the policy applies to each file and link.

use super::plan::LinkItem;
use super::side::{Kind, Meta, Side};
use moorline_api::sftp::ConflictPolicy;
use moorline_api::{KError, KResult};

/// `Rename` gives up after trying this many numbered names.
const RENAME_ATTEMPTS: u32 = 10_000;

/// Where a file goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Placement {
    CopyTo(String),
    /// Nothing to copy: `Skip` over an existing file, or `Resume` found it already complete.
    NotNeeded,
}

/// True when modification time `a` is known to be later than `b`.
pub(crate) fn is_newer(a: Option<u32>, b: Option<u32>) -> bool {
    matches!((a, b), (Some(a), Some(b)) if a > b)
}

/// `Resume` takes a destination of the source's size that is not older than the source as a
/// finished copy.
fn is_complete(existing: &Meta, source: &Meta) -> bool {
    existing.kind == Kind::File
        && existing.size == source.size
        && !is_newer(source.mtime, existing.mtime)
}

pub(crate) async fn place_file(
    dest: &Side,
    dst: &str,
    policy: ConflictPolicy,
    source: &Meta,
) -> KResult<Placement> {
    let Some(existing) = dest.meta(dst, false).await? else {
        return Ok(Placement::CopyTo(dst.to_owned()));
    };
    match policy {
        ConflictPolicy::Fail => Err(KError::Conflict(format!("{dst} already exists"))),
        ConflictPolicy::Skip => Ok(Placement::NotNeeded),
        ConflictPolicy::Resume if is_complete(&existing, source) => Ok(Placement::NotNeeded),
        ConflictPolicy::Rename => Ok(Placement::CopyTo(free_name(dest, dst).await?)),
        ConflictPolicy::Resume | ConflictPolicy::Overwrite if existing.kind == Kind::Dir => Err(
            KError::Conflict(format!("{dst} is a folder, not replaced by a file")),
        ),
        ConflictPolicy::Resume | ConflictPolicy::Overwrite => Ok(Placement::CopyTo(dst.to_owned())),
    }
}

/// Creates a link of a copied tree under the policy (`Rename` and `Resume` keep what is there).
pub(crate) async fn place_link(
    dest: &Side,
    link: &LinkItem,
    policy: ConflictPolicy,
) -> KResult<()> {
    if dest.meta(&link.dst, false).await?.is_some() {
        match policy {
            ConflictPolicy::Fail => {
                return Err(KError::Conflict(format!("{} already exists", link.dst)));
            }
            ConflictPolicy::Overwrite => dest.remove_file(&link.dst).await?,
            ConflictPolicy::Skip | ConflictPolicy::Resume | ConflictPolicy::Rename => {
                return Ok(());
            }
        }
    }
    dest.symlink(&link.target, &link.dst).await
}

async fn free_name(dest: &Side, dst: &str) -> KResult<String> {
    for n in 1..=RENAME_ATTEMPTS {
        let candidate = numbered(dst, n);
        if dest.meta(&candidate, false).await?.is_none() {
            return Ok(candidate);
        }
    }
    Err(KError::Conflict(format!("{dst}: no free name")))
}

/// `name (n).ext` next to `path`; works with `/` and `\` separators.
pub(crate) fn numbered(path: &str, n: u32) -> String {
    let split = path.rfind(['/', '\\']).map_or(0, |i| i + 1);
    let (dir, file) = path.split_at(split);
    let (stem, ext) = match file.rfind('.') {
        Some(dot) if dot > 0 => file.split_at(dot),
        _ => (file, ""),
    };
    format!("{dir}{stem} ({n}){ext}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta(size: u64, mtime: Option<u32>) -> Meta {
        Meta {
            kind: Kind::File,
            size,
            mode: None,
            mtime,
            atime: None,
        }
    }

    #[test]
    fn resume_trusts_a_destination_only_with_the_same_size_and_no_newer_source() {
        assert!(is_complete(&meta(10, Some(200)), &meta(10, Some(100))));
        assert!(is_complete(&meta(10, None), &meta(10, Some(100))));
        assert!(!is_complete(&meta(9, Some(200)), &meta(10, Some(100))));
        assert!(!is_complete(&meta(10, Some(100)), &meta(10, Some(200))));
    }

    #[test]
    fn numbered_names_keep_the_extension_and_folder() {
        assert_eq!(numbered("/srv/a.tar.gz", 1), "/srv/a.tar (1).gz");
        assert_eq!(numbered("/srv/notes", 2), "/srv/notes (2)");
        assert_eq!(numbered("/srv/.env", 1), "/srv/.env (1)");
        assert_eq!(numbered(r"C:\Users\me\x.txt", 3), r"C:\Users\me\x (3).txt");
    }
}
