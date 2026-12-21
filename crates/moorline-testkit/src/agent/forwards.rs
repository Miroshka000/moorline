//! `forward_open`, `forward_list`, `forward_close` and `audit_tail`.

use super::FakeAgentService;
use super::gate::Pass;
use super::plan::CallPlan;
use chrono::Utc;
use moorline_api::agent::{
    AgentMode, AuditTailReq, CallContext, ForwardCloseReq, ForwardOpenReq, MAX_FORWARD_TTL_MINUTES,
    RemoteSubject, ToolClass, ToolName,
};
use moorline_api::forward::{ForwardInfo, ForwardKind, ForwardSpec};
use moorline_api::ids::{ForwardId, HostId};
use moorline_api::model::{AuditEntry, AuditOutcome};
use moorline_api::{KError, KResult};

/// The policy subject of a forward: `L:127.0.0.1:8080:db:5432`, `R:…`, `D:127.0.0.1:1080`.
fn subject_of(kind: &ForwardKind) -> String {
    match kind {
        ForwardKind::Local {
            bind_addr,
            bind_port,
            target_host,
            target_port,
        } => {
            format!("L:{bind_addr}:{bind_port}:{target_host}:{target_port}")
        }
        ForwardKind::Remote {
            bind_addr,
            bind_port,
            target_host,
            target_port,
        } => {
            format!("R:{bind_addr}:{bind_port}:{target_host}:{target_port}")
        }
        ForwardKind::Dynamic {
            bind_addr,
            bind_port,
        } => format!("D:{bind_addr}:{bind_port}"),
    }
}

impl FakeAgentService {
    pub(super) async fn open_forward(
        &self,
        cx: &CallContext,
        req: ForwardOpenReq,
    ) -> KResult<ForwardId> {
        let subject = subject_of(&req.kind);
        let host = self
            .resolve_audited(cx, ToolName::ForwardOpen, &req.host, &subject)
            .await?;
        let plan = CallPlan::new(ToolName::ForwardOpen, &subject);
        let plan = self
            .on_host(
                cx,
                plan,
                &host,
                req.kind.class(),
                RemoteSubject::Name(subject),
            )
            .await?;
        let pass = self.gate.authorize(cx, &plan).await?;
        let minutes = req.ttl_minutes.clamp(1, MAX_FORWARD_TTL_MINUTES);
        let spec = ForwardSpec {
            host: host.id,
            kind: req.kind,
            auto_start: false,
            label: None,
            created_by: Some(cx.client.clone()),
            expires_at: Some(Utc::now() + chrono::Duration::minutes(i64::from(minutes))),
        };
        let result = self.gate.deps.forwards.open(spec).await;
        self.gate.finish(cx, &plan, pass, result).await
    }

    pub(super) async fn list_forwards(&self, cx: &CallContext) -> KResult<Vec<ForwardInfo>> {
        let plan = CallPlan::new(ToolName::ForwardList, "");
        let hidden = self.hidden_hosts().await;
        let hidden = self.gate.audited(cx, &plan, hidden).await?;
        let visible = self
            .gate
            .deps
            .forwards
            .list()
            .into_iter()
            .filter(|f| !hidden.contains(&f.spec.host))
            .collect();
        self.gate
            .finish(cx, &plan, Pass::ByPolicy, Ok(visible))
            .await
    }

    pub(super) async fn close_forward(
        &self,
        cx: &CallContext,
        req: ForwardCloseReq,
    ) -> KResult<()> {
        let id = req.forward;
        let plan = CallPlan::new(ToolName::ForwardClose, id.to_string());
        let own = self.own_forward(cx, id).await;
        let info = match self.gate.audited(cx, &plan, own).await? {
            Ok(info) => info,
            Err((outcome, error)) => return self.gate.refuse(cx, &plan, outcome, error).await,
        };
        let host = self.gate.deps.hosts.host(info.spec.host).await;
        let host = self.gate.audited(cx, &plan, host).await?;
        let plan = self
            .on_host(
                cx,
                plan,
                &host,
                ToolClass::Write,
                RemoteSubject::Name(id.to_string()),
            )
            .await?;
        let pass = self.gate.authorize(cx, &plan).await?;
        let result = self.gate.deps.forwards.close(id).await;
        self.gate.finish(cx, &plan, pass, result).await
    }

    /// The forward `id` if this client opened it; otherwise why not, for the audit log. A
    /// forward on a hidden host does not exist.
    async fn own_forward(
        &self,
        cx: &CallContext,
        id: ForwardId,
    ) -> KResult<Result<ForwardInfo, (AuditOutcome, KError)>> {
        let hidden = self.hidden_hosts().await?;
        let forwards = self.gate.deps.forwards.list();
        let Some(info) = forwards
            .into_iter()
            .find(|f| f.id == id && !hidden.contains(&f.spec.host))
        else {
            let error = KError::NotFound(format!("forward {id}"));
            let message = error.to_string();
            return Ok(Err((AuditOutcome::Error { message }, error)));
        };
        if info.spec.created_by.as_deref() != Some(cx.client.as_str()) {
            let error =
                KError::PolicyDenied("agents may close only the forwards they opened".into());
            return Ok(Err((AuditOutcome::DeniedByPolicy, error)));
        }
        Ok(Ok(info))
    }

    /// Newest first, without records about hidden hosts.
    pub(super) async fn audit_entries(
        &self,
        cx: &CallContext,
        req: AuditTailReq,
    ) -> KResult<Vec<AuditEntry>> {
        let plan = CallPlan::new(ToolName::AuditTail, req.limit.to_string());
        let hidden = self.hidden_hosts().await;
        let hidden = self.gate.audited(cx, &plan, hidden).await?;
        let result = self
            .gate
            .deps
            .audit
            .tail(req.limit as usize, None)
            .await
            .map(|entries| {
                entries
                    .into_iter()
                    .filter(|e| !e.record.hosts.iter().any(|h| hidden.contains(h)))
                    .collect()
            });
        self.gate.finish(cx, &plan, Pass::ByPolicy, result).await
    }

    async fn hidden_hosts(&self) -> KResult<Vec<HostId>> {
        Ok(self
            .gate
            .deps
            .hosts
            .hosts()
            .await?
            .into_iter()
            .filter(|h| h.agent_mode == AgentMode::Hidden)
            .map(|h| h.id)
            .collect())
    }
}
