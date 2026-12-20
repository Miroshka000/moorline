use super::{MAX_TREE_ENTRIES, PathPart, re_rooted};
use crate::call::CallPlan;
use crate::remote::{LastLink, is_remote_dir, policy_paths, walk_remote};
use crate::service::AgentServiceImpl;
use moorline_api::KResult;
use moorline_api::agent::{CallContext, FsOp, FsOpReq, ToolClass, ToolName};
use moorline_api::model::Host;
use moorline_api::shell::RemotePath;

impl AgentServiceImpl {
    /// `fs_op`: mkdir, remove, rename or chmod over SFTP. A recursive remove and a folder rename
    /// put everything inside the folder before the policy; renaming a folder counts as Exec.
    pub(crate) async fn fs_op(&self, cx: &CallContext, req: FsOpReq) -> KResult<()> {
        let tool = ToolName::FsOp;
        let args = describe(&req.op);
        let host = self.resolve_audited(cx, tool, &req.host, &args).await?;
        let plan = CallPlan::new(tool, args);
        match &req.op {
            FsOp::Mkdir { path, recursive } => {
                let part = PathPart {
                    path: path.as_str(),
                    last: LastLink::Keep,
                    class: req.op.class(),
                };
                let call = self.authorize_path(cx, plan, &host, part).await?;
                let result = call.connected.fs.mkdir(&call.real, *recursive).await;
                self.gate.finish(cx, &call.plan, call.ticket, result).await
            }
            FsOp::Chmod { path, mode } => {
                let part = PathPart {
                    path: path.as_str(),
                    last: LastLink::Follow,
                    class: req.op.class(),
                };
                let call = self.authorize_path(cx, plan, &host, part).await?;
                let result = call.connected.fs.chmod(&call.real, *mode).await;
                self.gate.finish(cx, &call.plan, call.ticket, result).await
            }
            FsOp::Remove { path, recursive } => {
                self.remove(cx, plan, &host, path, *recursive, req.op.class())
                    .await
            }
            FsOp::Rename { from, to } => self.rename(cx, plan, &host, from, to).await,
        }
    }

    async fn remove(
        &self,
        cx: &CallContext,
        plan: CallPlan,
        host: &Host,
        path: &RemotePath,
        recursive: bool,
        class: ToolClass,
    ) -> KResult<()> {
        let path = path.as_str();
        self.precheck_paths(cx, &plan, host, &[(path, class)])
            .await?;
        let connected = self.connect_fs(cx, &plan, host).await?;
        let fs = connected.fs.as_ref();
        let paths = policy_paths(fs, path, LastLink::Keep).await;
        let real = paths.real.clone();
        let entries = if recursive && is_remote_dir(fs, &real).await {
            match walk_remote(fs, &real, MAX_TREE_ENTRIES).await {
                Ok(entries) => entries,
                Err(error) => return self.gate.fail(cx, &plan, error).await,
            }
        } else {
            Vec::new()
        };
        let plan = self
            .add_policy_paths(cx, plan, host, paths, class, entries)
            .await?;
        let ticket = self.gate.authorize(cx, &plan).await?;
        let result = fs.remove(&real, recursive).await;
        self.gate.finish(cx, &plan, ticket, result).await
    }

    async fn rename(
        &self,
        cx: &CallContext,
        plan: CallPlan,
        host: &Host,
        from: &RemotePath,
        to: &RemotePath,
    ) -> KResult<()> {
        let (from, to) = (from.as_str(), to.as_str());
        let written = [(from, ToolClass::Write), (to, ToolClass::Write)];
        self.precheck_paths(cx, &plan, host, &written).await?;
        let connected = self.connect_fs(cx, &plan, host).await?;
        let fs = connected.fs.as_ref();
        let from_paths = policy_paths(fs, from, LastLink::Keep).await;
        let to_paths = policy_paths(fs, to, LastLink::Keep).await;
        let (real_from, real_to) = (from_paths.real.clone(), to_paths.real.clone());
        // A folder prepared elsewhere could be moved in place of a home or config folder.
        let folder = is_remote_dir(fs, &real_from).await;
        let (class, inside) = if folder {
            match walk_remote(fs, &real_from, MAX_TREE_ENTRIES).await {
                Ok(entries) => (ToolClass::Exec, entries),
                Err(error) => return self.gate.fail(cx, &plan, error).await,
            }
        } else {
            (ToolClass::Write, Vec::new())
        };
        let moved = re_rooted(&inside, &real_from, &real_to);
        let plan = self
            .add_policy_paths(cx, plan, host, from_paths, class, inside)
            .await?;
        let plan = self
            .add_policy_paths(cx, plan, host, to_paths, class, moved)
            .await?;
        let ticket = self.gate.authorize(cx, &plan).await?;
        let result = fs.rename(&real_from, &real_to).await;
        self.gate.finish(cx, &plan, ticket, result).await
    }
}

/// The operation as the approval bar and the audit log show it.
fn describe(op: &FsOp) -> String {
    match op {
        FsOp::Mkdir { path, recursive } => {
            format!("mkdir{} {path}", if *recursive { " -p" } else { "" })
        }
        FsOp::Remove { path, recursive } => {
            format!("remove{} {path}", if *recursive { " -r" } else { "" })
        }
        FsOp::Rename { from, to } => format!("rename {from} -> {to}"),
        FsOp::Chmod { path, mode } => format!("chmod {mode:o} {path}"),
    }
}
