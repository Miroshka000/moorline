//! `transfer` and `transfer_status`.

use super::FakeAgentService;
use super::plan::CallPlan;
use moorline_api::agent::{
    AgentEndpoint, CallContext, RemoteSubject, ToolClass, ToolName, TransferReq, TransferStatusReq,
};
use moorline_api::ids::TransferId;
use moorline_api::sftp::{Endpoint, TransferProgress, TransferSpec};
use moorline_api::{KError, KResult};

impl FakeAgentService {
    pub(super) async fn start_transfer(
        &self,
        cx: &CallContext,
        req: TransferReq,
    ) -> KResult<TransferId> {
        let args = format!(
            "{} -> {}",
            describe(&req.source),
            describe(&req.destination)
        );
        let plan = CallPlan::new(ToolName::Transfer, &args);
        let (source, plan) = self
            .endpoint(cx, plan, &req.source, ToolClass::Read, &args)
            .await?;
        let (destination, plan) = self
            .endpoint(cx, plan, &req.destination, ToolClass::Write, &args)
            .await?;
        let pass = self.gate.authorize(cx, &plan).await?;
        let spec = TransferSpec {
            source,
            destination,
            recursive: req.recursive,
            on_conflict: req.on_conflict,
            preserve: false,
            verify: req.verify,
        };
        let result = self.gate.deps.transfers.start(spec).await;
        self.gate.finish(cx, &plan, pass, result).await
    }

    /// The engine's endpoint for one side, and that side added to the plan.
    async fn endpoint(
        &self,
        cx: &CallContext,
        plan: CallPlan,
        side: &AgentEndpoint,
        class: ToolClass,
        args: &str,
    ) -> KResult<(Endpoint, CallPlan)> {
        match side {
            AgentEndpoint::Local { path } => {
                Ok((Endpoint::Local { path: path.clone() }, plan.local(path)))
            }
            AgentEndpoint::Remote { host, path } => {
                let host = self
                    .resolve_audited(cx, ToolName::Transfer, host, args)
                    .await?;
                let path = path.as_str().to_owned();
                let subject = RemoteSubject::Path(path.clone());
                let plan = self.on_host(cx, plan, &host, class, subject).await?;
                Ok((
                    Endpoint::Remote {
                        host: host.id,
                        path,
                    },
                    plan,
                ))
            }
        }
    }

    pub(super) async fn transfer_progress(
        &self,
        cx: &CallContext,
        req: TransferStatusReq,
    ) -> KResult<TransferProgress> {
        let plan = CallPlan::new(ToolName::TransferStatus, req.transfer.to_string());
        let result = self
            .gate
            .deps
            .transfers
            .status(req.transfer)
            .ok_or_else(|| KError::NotFound(format!("transfer {}", req.transfer)));
        self.gate
            .finish(cx, &plan, super::gate::Pass::ByPolicy, result)
            .await
    }
}

fn describe(side: &AgentEndpoint) -> String {
    match side {
        AgentEndpoint::Local { path } => format!("local:{path}"),
        AgentEndpoint::Remote { host, path } => format!("{host}:{path}"),
    }
}
