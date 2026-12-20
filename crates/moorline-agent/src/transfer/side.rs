//! One side of a transfer: a canonical path on this machine, or a host and the real path there,
//! with everything inside a copied folder.

use crate::call::CallPlan;
use crate::files::{Connected, MAX_TREE_ENTRIES};
use crate::local::{LocalPath, MoorlinePaths, canonicalize_local, kind_of_text, walk_local};
use crate::remote::{LastLink, PolicyPaths, is_remote_dir, lexical, policy_paths, walk_remote};
use crate::service::AgentServiceImpl;
use moorline_api::agent::{AgentEndpoint, CallContext, LocalEntry, ToolClass, ToolName};
use moorline_api::model::Host;
use moorline_api::sftp::Endpoint;
use moorline_api::{KError, KResult};
use std::sync::Arc;

pub enum Side {
    Local(LocalPath),
    Remote {
        host: Box<Host>,
        connected: Connected,
        paths: PolicyPaths,
        is_dir: bool,
    },
}

/// What is inside a copied folder, as paths below the folder (`/src/main.rs`).
pub struct Inside {
    /// The source side's own entries: local ones with their kind, or remote paths.
    pub local: Vec<LocalEntry>,
    pub remote: Vec<String>,
    pub relative: Vec<String>,
}

impl Side {
    pub fn endpoint(&self) -> Endpoint {
        match self {
            Side::Local(local) => Endpoint::Local {
                path: local.path.clone(),
            },
            Side::Remote { host, paths, .. } => Endpoint::Remote {
                host: host.id,
                path: paths.real.clone(),
            },
        }
    }

    /// `host:/path` or `this computer:C:/path`.
    pub fn describe(&self) -> String {
        match self {
            Side::Local(local) => format!("this computer:{}", local.path),
            Side::Remote { host, paths, .. } => format!("{}:{}", host.label, paths.real),
        }
    }
}

impl AgentServiceImpl {
    /// Resolves one side; `class` is Read for the source, Write for the destination. Failures
    /// are audited.
    pub(super) async fn side(
        &self,
        cx: &CallContext,
        plan: &CallPlan,
        endpoint: &AgentEndpoint,
        class: ToolClass,
    ) -> KResult<Side> {
        match endpoint {
            AgentEndpoint::Local { path } => match self.local_path(path).await {
                Ok(local) => Ok(Side::Local(local)),
                Err(error) => self.gate.fail(cx, plan, error).await,
            },
            AgentEndpoint::Remote { host, path } => {
                let host = self
                    .resolve_audited(cx, ToolName::Transfer, host, &plan.args)
                    .await?;
                let path = path.as_str();
                self.precheck_paths(cx, plan, &host, &[(path, class)])
                    .await?;
                let connected = self.connect_fs(cx, plan, &host).await?;
                let fs = connected.fs.as_ref();
                let paths = policy_paths(fs, path, LastLink::Follow).await;
                let is_dir = is_remote_dir(fs, &paths.real).await;
                Ok(Side::Remote {
                    host: Box::new(host),
                    connected,
                    paths,
                    is_dir,
                })
            }
        }
    }

    /// Everything inside the source folder; nothing for a file or a non-recursive copy.
    pub(super) async fn inside(
        &self,
        cx: &CallContext,
        plan: &CallPlan,
        source: &Side,
    ) -> KResult<Inside> {
        let walked = match source {
            Side::Local(root) if root.is_dir => self.walk_local(root).await.map(|local| Inside {
                relative: relative(local.iter().map(|e| e.path.as_str()), &root.path),
                local,
                remote: Vec::new(),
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
                    remote,
                    local: Vec::new(),
                }),
            _ => Ok(Inside {
                local: Vec::new(),
                remote: Vec::new(),
                relative: Vec::new(),
            }),
        };
        match walked {
            Ok(inside) => Ok(inside),
            Err(error) => self.gate.fail(cx, plan, error).await,
        }
    }

    async fn local_path(&self, path: &str) -> KResult<LocalPath> {
        let moorline = Arc::clone(&self.moorline);
        let raw = path.to_owned();
        tokio::task::spawn_blocking(move || canonicalize_local(&raw, &moorline))
            .await
            .map_err(|e| KError::Internal(format!("canonicalizing a local path: {e}")))?
    }

    async fn walk_local(&self, root: &LocalPath) -> KResult<Vec<LocalEntry>> {
        let moorline = Arc::clone(&self.moorline);
        let root = root.clone();
        tokio::task::spawn_blocking(move || walk_local(&root, &moorline, MAX_TREE_ENTRIES))
            .await
            .map_err(|e| KError::Internal(format!("walking a local folder: {e}")))?
    }
}

/// Local entries for a copy into the local folder `root`: paths below it with their kind.
pub fn local_entries(root: &str, relative: &[String], moorline: &MoorlinePaths) -> Vec<LocalEntry> {
    relative
        .iter()
        .map(|rest| {
            let path = format!("{}{rest}", root.trim_end_matches('/'));
            LocalEntry {
                kind: kind_of_text(&path, moorline),
                path,
            }
        })
        .collect()
}

/// Remote entries for a copy into the remote folder `root`.
pub fn remote_entries(root: &str, relative: &[String]) -> Vec<String> {
    relative
        .iter()
        .map(|rest| lexical(&format!("{root}{rest}")))
        .collect()
}

/// `/rest` of each path below `root`.
fn relative<'a>(paths: impl Iterator<Item = &'a str>, root: &str) -> Vec<String> {
    paths
        .filter_map(|p| p.strip_prefix(root.trim_end_matches('/')))
        .map(str::to_owned)
        .collect()
}
