//! What is inside a copied folder: the source's own entries, and where the copy puts them on
//! the destination. The policy checks every one of them.

use super::side::Side;
use crate::call::CallPlan;
use crate::files::MAX_TREE_ENTRIES;
use crate::local::{LocalPath, MoorlinePaths, new_local_path, walk_local};
use crate::remote::{lexical, walk_remote};
use crate::service::AgentServiceImpl;
use moorline_api::agent::{CallContext, LocalEntry};
use moorline_api::{KError, KResult};
use std::sync::Arc;

/// Entries of one side's policy part: local ones with their kind, or remote paths.
#[derive(Debug, Default)]
pub struct Contents {
    pub local: Vec<LocalEntry>,
    pub remote: Vec<String>,
}

/// Everything inside the source folder.
#[derive(Debug, Default)]
pub struct Inside {
    pub own: Contents,
    /// The same entries as paths below the folder (`/src/main.rs`).
    pub relative: Vec<String>,
}

impl Side {
    /// Where a copy puts `relative` paths on this side.
    pub fn copies(&self, relative: &[String], moorline: &MoorlinePaths) -> Contents {
        match self {
            Side::Local(local) => Contents {
                local: relative
                    .iter()
                    .map(|rest| {
                        let path = format!("{}{rest}", local.path.trim_end_matches('/'));
                        let new = new_local_path(&path, moorline);
                        LocalEntry {
                            path: new.path,
                            kind: new.kind,
                        }
                    })
                    .collect(),
                remote: Vec::new(),
            },
            Side::Remote { paths, .. } => Contents {
                local: Vec::new(),
                remote: relative
                    .iter()
                    .map(|rest| lexical(&format!("{}{rest}", paths.real)))
                    .collect(),
            },
        }
    }
}

impl AgentServiceImpl {
    /// Everything inside the source folder; nothing for a file. A failure is audited.
    pub(super) async fn inside(
        &self,
        cx: &CallContext,
        plan: &CallPlan,
        source: &Side,
    ) -> KResult<Inside> {
        let walked = match source {
            Side::Local(root) if root.is_dir => self.walk_local(root).await.map(|local| Inside {
                relative: relative(local.iter().map(|e| e.path.as_str()), &root.path),
                own: Contents {
                    local,
                    remote: Vec::new(),
                },
            }),
            Side::Remote {
                connected,
                paths,
                is_dir: true,
                ..
            } => walk_remote(connected.fs.as_ref(), &paths.real, MAX_TREE_ENTRIES)
                .await
                .map(|remote| Inside {
                    relative: relative(remote.iter().map(String::as_str), &paths.real),
                    own: Contents {
                        local: Vec::new(),
                        remote,
                    },
                }),
            _ => Ok(Inside::default()),
        };
        match walked {
            Ok(inside) => Ok(inside),
            Err(error) => self.gate.fail(cx, plan, error).await,
        }
    }

    async fn walk_local(&self, root: &LocalPath) -> KResult<Vec<LocalEntry>> {
        let moorline = Arc::clone(&self.moorline);
        let root = root.clone();
        let walked =
            tokio::task::spawn_blocking(move || walk_local(&root, &moorline, MAX_TREE_ENTRIES))
                .await
                .map_err(|e| KError::Internal(format!("walking a local folder: {e}")))?;
        Ok(walked?)
    }
}

/// `/rest` of each path below `root`.
fn relative<'a>(paths: impl Iterator<Item = &'a str>, root: &str) -> Vec<String> {
    paths
        .filter_map(|p| p.strip_prefix(root.trim_end_matches('/')))
        .map(str::to_owned)
        .collect()
}
