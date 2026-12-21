use crate::call::CallPlan;
use crate::error::AgentError;
use crate::service::AgentServiceImpl;
use chrono::Utc;
use moorline_api::agent::{
    CallContext, ForwardCloseReq, ForwardListReq, ForwardOpenReq, MAX_FORWARD_TTL_MINUTES,
    MAX_LIST_LIMIT, RemoteSubject, ToolClass, ToolName,
};
use moorline_api::forward::{ForwardInfo, ForwardKind, ForwardSpec};
use moorline_api::ids::ForwardId;
use moorline_api::model::AuditOutcome;
use moorline_api::{KError, KResult};

impl AgentServiceImpl {
    /// `forward_open`: a forward of the calling client that closes itself after its TTL.
    pub(crate) async fn forward_open(
        &self,
        cx: &CallContext,
        req: ForwardOpenReq,
    ) -> KResult<ForwardId> {
        let tool = ToolName::ForwardOpen;
        let subject = forward_subject(&req.kind);
        let minutes = req.ttl_minutes.clamp(1, MAX_FORWARD_TTL_MINUTES);
        let args = format!("{subject} for {minutes} min");
        let host = self.resolve_audited(cx, tool, &req.host, &args).await?;
        let plan = CallPlan::new(tool, args);
        let plan = self
            .on_host(
                cx,
                plan,
                &host,
                req.kind.class(),
                RemoteSubject::Name(subject),
                Vec::new(),
            )
            .await?;
        let ticket = self.gate.authorize(cx, &plan).await?;
        let spec = ForwardSpec {
            host: host.id,
            kind: req.kind,
            auto_start: false,
            label: None,
            created_by: Some(cx.client.clone()),
            expires_at: Some(Utc::now() + chrono::Duration::minutes(i64::from(minutes))),
        };
        let result = self.forwards.open(spec).await;
        self.gate.finish(cx, &plan, ticket, result).await
    }

    /// `forward_list`: forwards on hosts agents may see.
    pub(crate) async fn forward_list(
        &self,
        cx: &CallContext,
        _req: ForwardListReq,
    ) -> KResult<Vec<ForwardInfo>> {
        let plan = CallPlan::new(ToolName::ForwardList, "");
        let ticket = self.gate.pass(cx, &plan);
        let result = self.hidden_hosts().await.map(|hidden| {
            self.forwards
                .list()
                .into_iter()
                .filter(|f| !hidden.contains(&f.spec.host))
                .take(MAX_LIST_LIMIT as usize)
                .collect()
        });
        self.gate.finish(cx, &plan, ticket, result).await
    }

    /// `forward_close`: only a forward this client opened.
    pub(crate) async fn forward_close(
        &self,
        cx: &CallContext,
        req: ForwardCloseReq,
    ) -> KResult<()> {
        let id = req.forward;
        let plan = CallPlan::new(ToolName::ForwardClose, id.to_string());
        let info = match self.visible_forward(id).await {
            Ok(info) => info,
            Err(error) => return self.gate.fail(cx, &plan, error).await,
        };
        if info.spec.created_by.as_deref() != Some(cx.client.as_str()) {
            let error =
                KError::PolicyDenied("agents may close only the forwards they opened".into());
            return self
                .gate
                .refuse(cx, &plan, AuditOutcome::DeniedByPolicy, error)
                .await;
        }
        let host = match self.hosts.host(info.spec.host).await {
            Ok(host) => host,
            Err(error) => return self.gate.fail(cx, &plan, error).await,
        };
        let subject = RemoteSubject::Name(id.to_string());
        let plan = self
            .on_host(cx, plan, &host, ToolClass::Write, subject, Vec::new())
            .await?;
        let ticket = self.gate.authorize(cx, &plan).await?;
        let result = self.forwards.close(id).await;
        self.gate.finish(cx, &plan, ticket, result).await
    }

    /// The forward `id` unless it is on a hidden host (then it does not exist).
    async fn visible_forward(&self, id: ForwardId) -> KResult<ForwardInfo> {
        let hidden = self.hidden_hosts().await?;
        self.forwards
            .list()
            .into_iter()
            .find(|f| f.id == id && !hidden.contains(&f.spec.host))
            .ok_or_else(|| AgentError::NotFound(format!("forward {id}")).into())
    }
}

/// The policy subject of a forward: `L:127.0.0.1:8080:db:5432`, `R:…`, `D:127.0.0.1:1080`.
fn forward_subject(kind: &ForwardKind) -> String {
    match kind {
        ForwardKind::Local {
            bind_addr,
            bind_port,
            target_host,
            target_port,
        } => format!("L:{bind_addr}:{bind_port}:{target_host}:{target_port}"),
        ForwardKind::Remote {
            bind_addr,
            bind_port,
            target_host,
            target_port,
        } => format!("R:{bind_addr}:{bind_port}:{target_host}:{target_port}"),
        ForwardKind::Dynamic {
            bind_addr,
            bind_port,
        } => format!("D:{bind_addr}:{bind_port}"),
    }
}
