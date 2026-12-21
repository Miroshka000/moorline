use super::contents::{Contents, Inside};
use super::side::Side;
use crate::call::CallPlan;
use crate::error::AgentError;
use crate::service::AgentServiceImpl;
use moorline_api::KResult;
use moorline_api::agent::{
    AgentEndpoint, CallContext, ToolClass, ToolName, TransferReq, TransferStatusReq,
};
use moorline_api::ids::TransferId;
use moorline_api::sftp::{TransferProgress, TransferSpec};

impl AgentServiceImpl {
    /// `transfer`: between hosts or between a host and this machine. Both sides are checked
    /// (the source reads, the destination writes); a copied folder is walked first, so every
    /// file inside meets the rules, and the engine gets exactly the paths that were checked.
    pub(crate) async fn transfer(&self, cx: &CallContext, req: TransferReq) -> KResult<TransferId> {
        let plan = CallPlan::new(ToolName::Transfer, written(&req));
        let source = self.side(cx, &plan, &req.source, ToolClass::Read).await?;
        let destination = self
            .side(cx, &plan, &req.destination, ToolClass::Write)
            .await?;
        let inside = if req.recursive {
            self.inside(cx, &plan, &source).await?
        } else {
            Inside::default()
        };
        let plan = self
            .transfer_plan(cx, plan, &source, &destination, inside)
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
            let hosts = plan.hosts.iter().map(|h| h.id).collect();
            self.own_transfers.add(*id, &cx.client, hosts);
        }
        self.gate.finish(cx, &plan, ticket, result).await
    }

    /// Both sides in the plan, each with what the copy reads or writes inside the folder.
    async fn transfer_plan(
        &self,
        cx: &CallContext,
        plan: CallPlan,
        source: &Side,
        destination: &Side,
        inside: Inside,
    ) -> KResult<CallPlan> {
        let count = match inside.relative.len() {
            0 => String::new(),
            n => format!("\n{n} files and folders inside"),
        };
        let detail = format!("{} -> {}{count}", source.describe(), destination.describe());
        let copies = destination.copies(&inside.relative, &self.moorline);
        let plan = plan.with_detail(detail);
        let plan = self
            .add_side(cx, plan, source, ToolClass::Read, inside.own)
            .await?;
        self.add_side(cx, plan, destination, ToolClass::Write, copies)
            .await
    }

    async fn add_side(
        &self,
        cx: &CallContext,
        plan: CallPlan,
        side: &Side,
        class: ToolClass,
        contents: Contents,
    ) -> KResult<CallPlan> {
        match side {
            Side::Local(path) => Ok(plan.local(path, contents.local, class)),
            Side::Remote { host, paths, .. } => {
                self.add_policy_paths(cx, plan, host, paths.clone(), class, contents.remote)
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
        let result = self.hidden_hosts().await.and_then(|hidden| {
            self.own_transfers
                .visible_to(req.transfer, &cx.client, &hidden)
                .then(|| self.transfers.status(req.transfer))
                .flatten()
                .ok_or_else(|| AgentError::NotFound(format!("transfer {}", req.transfer)).into())
        });
        self.gate.finish(cx, &plan, ticket, result).await
    }
}

/// The request as the agent wrote it, for the audit log.
fn written(req: &TransferReq) -> String {
    let side = |side: &AgentEndpoint| match side {
        AgentEndpoint::Local { path } => format!("local:{path}"),
        AgentEndpoint::Remote { host, path } => format!("{host}:{path}"),
    };
    let recursive = if req.recursive { " (recursive)" } else { "" };
    format!(
        "{} -> {}{recursive}",
        side(&req.source),
        side(&req.destination)
    )
}
