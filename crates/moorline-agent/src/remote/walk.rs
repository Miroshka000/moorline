use super::join;
use crate::error::AgentError;
use moorline_api::KResult;
use moorline_api::sftp::{FileKind, RemoteFs};

/// Everything inside the remote folder `root` (a real path): what a recursive copy reads, a
/// recursive remove deletes or a folder rename moves. Links are listed, not followed. More than
/// `limit` entries is an error: the policy must see all of them.
pub async fn walk_remote(fs: &dyn RemoteFs, root: &str, limit: usize) -> KResult<Vec<String>> {
    let mut entries = Vec::new();
    let mut folders = vec![root.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in fs.list(&folder).await? {
            let path = join(&folder, &entry.name);
            if entry.kind == FileKind::Dir {
                folders.push(path.clone());
            }
            entries.push(path);
            if entries.len() > limit {
                return Err(AgentError::TooManyEntries {
                    folder: root.to_owned(),
                    limit,
                }
                .into());
            }
        }
    }
    Ok(entries)
}

/// The file at `path` is a folder (not following a last link).
pub async fn is_remote_dir(fs: &dyn RemoteFs, path: &str) -> bool {
    fs.stat(path)
        .await
        .is_ok_and(|entry| entry.kind == FileKind::Dir)
}
