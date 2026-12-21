//! One side of a transfer: a canonical path on this machine, or a host and the real path there.

use crate::call::CallPlan;
use crate::files::Connected;
use crate::local::{LocalPath, canonicalize_local};
use crate::remote::{LastLink, PolicyPaths, is_remote_dir, policy_paths};
use crate::service::AgentServiceImpl;
use moorline_api::agent::{AgentEndpoint, CallContext, ToolClass, ToolName};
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

    async fn local_path(&self, path: &str) -> KResult<LocalPath> {
        let moorline = Arc::clone(&self.moorline);
        let raw = path.to_owned();
        let canonical = tokio::task::spawn_blocking(move || canonicalize_local(&raw, &moorline))
            .await
            .map_err(|e| KError::Internal(format!("canonicalizing a local path: {e}")))?;
        Ok(canonical?)
    }
}
