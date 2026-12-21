//! Folder operations: `mkdir -p` and a recursive remove that never follows symlinks.

use crate::channel::{SftpChannel, SftpError, kind_of};
use crate::path::{is_plain_raw_name, is_root, parent, trim_end_slashes};
use futures::future::BoxFuture;
use futures::{StreamExt, TryStreamExt};
use moorline_api::sftp::FileKind;
use moorline_api::{KError, KResult};

/// Files removed at once inside one folder.
const REMOVES_IN_FLIGHT: usize = 32;

pub(super) async fn mkdir(channel: &SftpChannel, path: &str, recursive: bool) -> KResult<()> {
    let path = trim_end_slashes(path);
    if recursive {
        return mkdir_all(channel, path).await;
    }
    match channel.mkdir(path).await {
        Ok(()) => Ok(()),
        Err(error) if error.is_failure() && channel.lstat(path).await.is_ok() => {
            Err(KError::Conflict(format!("{path} already exists")))
        }
        Err(error) => Err(error.into()),
    }
}

/// `mkdir -p` for the transfer engine.
pub(crate) async fn make_dirs(channel: &SftpChannel, path: &str) -> KResult<()> {
    mkdir_all(channel, trim_end_slashes(path)).await
}

/// Creates `path` and its missing parents; an existing folder (or a link to one) is fine.
fn mkdir_all<'a>(channel: &'a SftpChannel, path: &'a str) -> BoxFuture<'a, KResult<()>> {
    Box::pin(async move {
        match channel.mkdir(path).await {
            Ok(()) => Ok(()),
            Err(SftpError::NotFound(_)) if parent(path) != path && !is_root(path) => {
                mkdir_all(channel, parent(path)).await?;
                match channel.mkdir(path).await {
                    Ok(()) => Ok(()),
                    Err(error) => existing_folder(channel, path, error).await,
                }
            }
            Err(error) => existing_folder(channel, path, error).await,
        }
    })
}

/// `mkdir` of `path` failed with `error`: fine if a folder is already there.
async fn existing_folder(channel: &SftpChannel, path: &str, error: SftpError) -> KResult<()> {
    match channel.stat(path).await {
        Ok(attrs) if kind_of(&attrs) == FileKind::Dir => Ok(()),
        Ok(_) => Err(KError::Conflict(format!(
            "{path} exists and is not a folder"
        ))),
        Err(_) => Err(error.into()),
    }
}

pub(super) async fn remove(channel: &SftpChannel, path: &str, recursive: bool) -> KResult<()> {
    // A trailing slash would make the server follow a symlink to a folder.
    let path = trim_end_slashes(path);
    if is_root(path) {
        return Err(KError::Invalid("refusing to remove /".to_owned()));
    }
    let attrs = channel.lstat(path).await?;
    if kind_of(&attrs) != FileKind::Dir {
        return Ok(channel.remove(path).await?);
    }
    if recursive {
        return remove_tree(channel, path.as_bytes().to_vec()).await;
    }
    match channel.rmdir(path).await {
        Ok(()) => Ok(()),
        Err(error) if error.is_failure() => {
            let has_entries = channel.read_dir(path).await.is_ok_and(|e| !e.is_empty());
            if has_entries {
                Err(KError::Invalid(format!("{path} is not empty")))
            } else {
                Err(error.into())
            }
        }
        Err(error) => Err(error.into()),
    }
}

/// Removes everything in `dir`, then `dir`. Listings report links as links (lstat), so a link
/// to a folder is unlinked, never entered; before entering a subfolder it is checked again.
/// Paths are raw bytes: names that are not UTF-8 are removed too.
fn remove_tree(channel: &SftpChannel, dir: Vec<u8>) -> BoxFuture<'_, KResult<()>> {
    Box::pin(async move {
        let mut entries = channel.read_dir(&dir).await?;
        // `../x` from a lying server would remove outside the folder.
        entries.retain(|entry| {
            let plain = is_plain_raw_name(&entry.raw_name);
            if !plain {
                tracing::warn!(name = %entry.name.escape_debug(), "the server listed an impossible name");
            }
            plain
        });
        let (folders, others): (Vec<_>, Vec<_>) = entries
            .into_iter()
            .partition(|entry| kind_of(&entry.attrs) == FileKind::Dir);
        futures::stream::iter(others)
            .map(|entry| {
                let path = join_bytes(&dir, &entry.raw_name);
                async move { channel.remove(&path).await }
            })
            .buffer_unordered(REMOVES_IN_FLIGHT)
            .try_collect::<()>()
            .await?;
        for folder in folders {
            let path = join_bytes(&dir, &folder.raw_name);
            // Replaced by a link since the listing? Unlink it instead of entering.
            if kind_of(&channel.lstat(&path).await?) == FileKind::Dir {
                remove_tree(channel, path).await?;
            } else {
                channel.remove(&path).await?;
            }
        }
        Ok(channel.rmdir(&dir).await?)
    })
}

fn join_bytes(dir: &[u8], name: &[u8]) -> Vec<u8> {
    let mut path = dir.to_vec();
    if !path.ends_with(b"/") {
        path.push(b'/');
    }
    path.extend_from_slice(name);
    path
}
