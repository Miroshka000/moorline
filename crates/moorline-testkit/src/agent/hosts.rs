//! Host references, the facts the policy needs, and the host tools.

use super::FakeAgentService;
use super::plan::CallPlan;
use moorline_api::agent::{
    AgentMode, CallContext, HostFacts, HostReq, HostStatus, HostSummary, HostsListReq,
    RemoteSubject, ToolClass, ToolName,
};
use moorline_api::event::SessionState;
use moorline_api::ids::{GroupId, HostId};
use moorline_api::model::{AuditOutcome, Group, Host};
use moorline_api::ssh::{ConnectOptions, SessionLease};
use moorline_api::{Candidate, KError, KResult};

impl FakeAgentService {
    /// `host` is an id or a label only one visible host has; hidden hosts do not exist.
    pub(super) async fn resolve(&self, host: &str) -> KResult<Host> {
        let visible: Vec<Host> = self
            .gate
            .deps
            .hosts
            .hosts()
            .await?
            .into_iter()
            .filter(|h| h.agent_mode != AgentMode::Hidden)
            .collect();
        if let Some(by_id) = visible.iter().find(|h| h.id.to_string() == host) {
            return Ok(by_id.clone());
        }
        let mut matching: Vec<Host> = visible.into_iter().filter(|h| h.label == host).collect();
        match matching.len() {
            0 => Err(KError::NotFound(format!("host `{host}`"))),
            1 => Ok(matching.remove(0)),
            _ => Err(KError::Ambiguous {
                what: format!("host `{host}`"),
                candidates: matching
                    .iter()
                    .map(|h| Candidate {
                        id: h.id.to_string(),
                        label: h.label.clone(),
                    })
                    .collect(),
            }),
        }
    }

    /// Resolves `host` and audits a failure, so unknown hosts show up in the log too.
    pub(super) async fn resolve_audited(
        &self,
        cx: &CallContext,
        tool: ToolName,
        host: &str,
        args: &str,
    ) -> KResult<Host> {
        match self.resolve(host).await {
            Ok(host) => Ok(host),
            Err(error) => {
                let plan = CallPlan::new(tool, args);
                let outcome = AuditOutcome::Error {
                    message: error.to_string(),
                };
                self.gate.refuse(cx, &plan, outcome, error).await
            }
        }
    }

    pub(super) async fn facts(&self, host: &Host) -> KResult<HostFacts> {
        let groups = self.gate.deps.hosts.groups().await?;
        Ok(HostFacts {
            id: host.id,
            mode: host.agent_mode,
            groups: ancestors(host.group, &groups),
            tags: host.tags.clone(),
        })
    }

    /// One remote part on `host`; a failure to read the facts is audited.
    pub(super) async fn on_host(
        &self,
        cx: &CallContext,
        plan: CallPlan,
        host: &Host,
        class: ToolClass,
        subject: RemoteSubject,
    ) -> KResult<CallPlan> {
        let facts = self.facts(host).await;
        let facts = self.gate.audited(cx, &plan, facts).await?;
        Ok(plan.remote(host, facts, class, subject))
    }

    /// A session to `host`, shared with the UI, opened on behalf of the calling client.
    pub(super) async fn session(&self, cx: &CallContext, host: HostId) -> KResult<SessionLease> {
        let opts = ConnectOptions {
            reuse: true,
            timeout: None,
            initiator: Some(cx.client.clone()),
        };
        self.gate.deps.sessions.connect(host, opts).await
    }

    pub(super) fn summary(&self, host: &Host) -> HostSummary {
        let connected = self
            .gate
            .deps
            .sessions
            .sessions()
            .iter()
            .any(|s| s.host == host.id && s.state == SessionState::Connected);
        HostSummary {
            id: host.id,
            label: host.label.clone(),
            address: host.address.clone(),
            username: host.username.clone(),
            tags: host.tags.clone(),
            mode: host.agent_mode,
            connected,
        }
    }

    pub(super) async fn list_hosts(&self, req: HostsListReq) -> KResult<Vec<HostSummary>> {
        let query = req.query.map(|q| q.to_lowercase());
        let hosts = self.gate.deps.hosts.hosts().await?;
        Ok(hosts
            .iter()
            .filter(|h| h.agent_mode != AgentMode::Hidden)
            .filter(|h| req.tag.as_ref().is_none_or(|tag| h.tags.contains(tag)))
            .filter(|h| {
                query.as_ref().is_none_or(|q| {
                    h.label.to_lowercase().contains(q) || h.address.to_lowercase().contains(q)
                })
            })
            .map(|h| self.summary(h))
            .collect())
    }

    pub(super) async fn status_of(&self, cx: &CallContext, req: HostReq) -> KResult<HostStatus> {
        let host = self
            .resolve_audited(cx, ToolName::HostStatus, &req.host, &req.host)
            .await?;
        let plan = CallPlan::new(ToolName::HostStatus, &host.label);
        let plan = self
            .on_host(
                cx,
                plan,
                &host,
                ToolClass::Read,
                RemoteSubject::Name(String::new()),
            )
            .await?;
        let pass = self.gate.authorize(cx, &plan).await?;
        // Like the real tool, the facts come over a session to the host.
        let result = self.session(cx, host.id).await.map(|_lease| {
            let facts = self.remote.facts(&host);
            HostStatus {
                host: self.summary(&host),
                os: Some(facts.os),
                kernel: Some(facts.kernel),
                uptime_secs: Some(facts.uptime_secs),
                load: Some(facts.load),
                cpu_count: Some(facts.cpu_count),
                mem_total_mb: Some(facts.mem_total_mb),
                mem_used_mb: Some(facts.mem_used_mb),
                disks: facts.disks,
                docker_available: facts.docker.is_some(),
                systemd_available: true,
            }
        });
        self.gate.finish(cx, &plan, pass, result).await
    }
}

/// The host's group and all its ancestors (a cycle stops the walk).
fn ancestors(start: Option<GroupId>, groups: &[Group]) -> Vec<GroupId> {
    let mut chain = Vec::new();
    let mut next = start;
    while let Some(id) = next.filter(|id| !chain.contains(id)) {
        chain.push(id);
        next = groups.iter().find(|g| g.id == id).and_then(|g| g.parent);
    }
    chain
}
