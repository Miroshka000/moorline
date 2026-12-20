use super::side::{Inside, Side, local_entries, remote_entries};
use crate::call::CallPlan;
use crate::service::AgentServiceImpl;
use crate::sync::lock;
use moorline_api::agent::{
    AgentEndpoint, CallContext, ToolClass, ToolName, TransferReq, TransferStatusReq,
};
use moorline_api::ids::TransferId;
use moorline_api::sftp::{TransferProgress, TransferSpec};
use moorline_api::{KError, KResult};

impl AgentServiceImpl {
    /// `transfer`: between hosts or between a host and this machine. Both sides are checked
    /// (the source reads, the destination writes); a copied folder is walked first, so every
    /// file inside meets the rules, and the engine gets exactly the paths that were checked.
    pub(crate) async fn transfer(&self, cx: &CallContext, req: TransferReq) -> KResult<TransferId> {
        let args = format!(
            "{} -> {}{}",
            written(&req.source),
            written(&req.destination),
            if req.recursive { " (recursive)" } else { "" }
        );
        let plan = CallPlan::new(ToolName::Transfer, args);
        let source = self.side(cx, &plan, &req.source, ToolClass::Read).await?;
        let destination = self
            .side(cx, &plan, &req.destination, ToolClass::Write)
            .await?;
        let inside = if req.recursive {
            self.inside(cx, &plan, &source).await?
        } else {
            Inside {
                local: Vec::new(),
                remote: Vec::new(),
                relative: Vec::new(),
            }
        };
        let detail = format!(
            "{} -> {}{}",
            source.describe(),
            destination.describe(),
            match inside.relative.len() {
                0 => String::new(),
                n => format!("\n{n} files and folders inside"),
            }
        );
        let plan = plan.with_detail(detail);
        let relative = inside.relative.clone();
        let plan = self
            .add_side(
                cx,
                plan,
                &source,
                ToolClass::Read,
                inside.local,
                inside.remote,
            )
            .await?;
        let (dest_local, dest_remote) = match &destination {
            Side::Local(local) => (
                local_entries(&local.path, &relative, &self.moorline),
                Vec::new(),
            ),
            Side::Remote { paths, .. } => (Vec::new(), remote_entries(&paths.real, &relative)),
        };
        let plan = self
            .add_side(
                cx,
                plan,
                &destination,
                ToolClass::Write,
                dest_local,
                dest_remote,
            )
            .await?;
        let ticket = self.gate.authorize(cx, &plan).await?;
        let spec = TransferSpec {
            source: source.endpoint(),
            destination: destination.endpoint(),
            recursive: req.recursive,
            on_conflict: req.on_conflict,
            preserve: false,
            verify: req.verify,
        };
        let result = self.transfers.start(spec).await;
        if let Ok(id) = &result {
            lock(&self.own_transfers).insert(*id, cx.client.clone());
        }
        self.gate.finish(cx, &plan, ticket, result).await
    }

    async fn add_side(
        &self,
        cx: &CallContext,
        plan: CallPlan,
        side: &Side,
        class: ToolClass,
        local: Vec<moorline_api::agent::LocalEntry>,
        remote: Vec<String>,
    ) -> KResult<CallPlan> {
        match side {
            Side::Local(path) => Ok(plan.local(path, local, class)),
            Side::Remote { host, paths, .. } => {
                self.add_policy_paths(cx, plan, host, paths.clone(), class, remote)
                    .await
            }
        }
    }

    /// `transfer_status`: progress of a transfer this client started.
    pub(crate) async fn transfer_status(
        &self,
        cx: &CallContext,
        req: TransferStatusReq,
    ) -> KResult<TransferProgress> {
        let plan = CallPlan::new(ToolName::TransferStatus, req.transfer.to_string());
        let ticket = self.gate.pass(cx, &plan);
        let own = lock(&self.own_transfers)
            .get(&req.transfer)
            .is_some_and(|client| *client == cx.client);
        let result = own
            .then(|| self.transfers.status(req.transfer))
            .flatten()
            .ok_or_else(|| KError::NotFound(format!("transfer {}", req.transfer)));
        self.gate.finish(cx, &plan, ticket, result).await
    }
}

/// A side as the agent wrote it, for the audit log.
fn written(side: &AgentEndpoint) -> String {
    match side {
        AgentEndpoint::Local { path } => format!("local:{path}"),
        AgentEndpoint::Remote { host, path } => format!("{host}:{path}"),
    }
}
