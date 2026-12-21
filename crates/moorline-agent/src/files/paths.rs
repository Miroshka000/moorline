//! Steps of every tool that names a remote path: refuse early what the written path already
//! makes impossible, connect, then put the real path (and the written one) into the plan.

use crate::call::{CallPlan, Ticket};
use crate::remote::{LastLink, PolicyPaths, lexical, policy_paths};
use crate::service::AgentServiceImpl;
use moorline_api::KResult;
use moorline_api::agent::{CallContext, RemoteSubject, ToolClass};
use moorline_api::model::Host;
use moorline_api::sftp::RemoteFs;
use moorline_api::ssh::SessionLease;
use std::sync::Arc;

/// Files and folders a recursive copy, remove or folder rename may cover.
pub const MAX_TREE_ENTRIES: usize = 100_000;

/// A connected host's file system.
pub struct Connected {
    /// Keeps the session up while the call uses it.
    pub _lease: SessionLease,
    pub fs: Arc<dyn RemoteFs>,
}

/// One path a call acts on.
#[derive(Debug, Clone, Copy)]
pub struct PathPart<'a> {
    pub path: &'a str,
    pub last: LastLink,
    pub class: ToolClass,
}

/// A call on one remote path that the policy let through.
pub struct PathCall {
    pub plan: CallPlan,
    pub ticket: Ticket,
    pub connected: Connected,
    /// The real path: what the call acts on.
    pub real: String,
}

impl AgentServiceImpl {
    /// The steps of a call on one path: early refusal, connection, real path, decision.
    pub(crate) async fn authorize_path(
        &self,
        cx: &CallContext,
        plan: CallPlan,
        host: &Host,
        part: PathPart<'_>,
    ) -> KResult<PathCall> {
        self.precheck_paths(cx, &plan, host, &[(part.path, part.class)])
            .await?;
        let connected = self.connect_fs(cx, &plan, host).await?;
        let (plan, real) = self
            .add_path(cx, plan, host, connected.fs.as_ref(), part)
            .await?;
        let ticket = self.gate.authorize(cx, &plan).await?;
        Ok(PathCall {
            plan,
            ticket,
            connected,
            real,
        })
    }

    /// Refuses before connecting what the policy denies for the written paths (a read-only host,
    /// a deny rule): the real paths can only add to that.
    pub(crate) async fn precheck_paths(
        &self,
        cx: &CallContext,
        plan: &CallPlan,
        host: &Host,
        paths: &[(&str, ToolClass)],
    ) -> KResult<()> {
        let mut written = plan.clone();
        for (path, class) in paths {
            let subject = RemoteSubject::Path(lexical(path));
            written = self
                .on_host(cx, written, host, *class, subject, Vec::new())
                .await?;
        }
        self.gate.precheck(cx, &written).await
    }

    /// The host's file system; a failure to connect is audited.
    pub(crate) async fn connect_fs(
        &self,
        cx: &CallContext,
        plan: &CallPlan,
        host: &Host,
    ) -> KResult<Connected> {
        match self.remote_fs(cx, host.id).await {
            Ok((lease, fs)) => Ok(Connected { _lease: lease, fs }),
            Err(error) => self.gate.fail(cx, plan, error).await,
        }
    }

    /// `plan` with the policy paths of `part`. Returns the real path too: it is what the call
    /// then acts on.
    pub(crate) async fn add_path(
        &self,
        cx: &CallContext,
        plan: CallPlan,
        host: &Host,
        fs: &dyn RemoteFs,
        part: PathPart<'_>,
    ) -> KResult<(CallPlan, String)> {
        let paths = policy_paths(fs, part.path, part.last).await;
        let real = paths.real.clone();
        let plan = self
            .add_policy_paths(cx, plan, host, paths, part.class, Vec::new())
            .await?;
        Ok((plan, real))
    }

    /// `plan` with one part per policy path; `entries` go with the real path.
    pub(crate) async fn add_policy_paths(
        &self,
        cx: &CallContext,
        mut plan: CallPlan,
        host: &Host,
        paths: PolicyPaths,
        class: ToolClass,
        entries: Vec<String>,
    ) -> KResult<CallPlan> {
        let mut entries = Some(entries);
        for path in paths.all() {
            let subject = RemoteSubject::Path(path);
            let part_entries = entries.take().unwrap_or_default();
            plan = self
                .on_host(cx, plan, host, class, subject, part_entries)
                .await?;
        }
        Ok(plan)
    }
}

/// `entries` of the folder `from` as paths below `to`: where a copy or a move puts them.
pub fn re_rooted(entries: &[String], from: &str, to: &str) -> Vec<String> {
    entries
        .iter()
        .filter_map(|entry| entry.strip_prefix(from))
        .map(|rest| format!("{}{rest}", to.trim_end_matches('/')))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_move_with_their_folder() {
        let entries = vec!["/srv/a/x".to_owned(), "/srv/a/d/y".to_owned()];
        assert_eq!(
            re_rooted(&entries, "/srv/a", "/home/u/.ssh"),
            ["/home/u/.ssh/x", "/home/u/.ssh/d/y"]
        );
    }
}
