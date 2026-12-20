//! Host references from agents, and the facts about a host the policy needs.

use crate::call::CallPlan;
use crate::error::AgentError;
use crate::service::AgentServiceImpl;
use moorline_api::agent::{AgentMode, CallContext, HostFacts, ToolName};
use moorline_api::event::SessionState;
use moorline_api::ids::{GroupId, HostId};
use moorline_api::model::{Group, Host};
use moorline_api::{Candidate, KResult};

impl AgentServiceImpl {
    /// `host` is an id or a label only one visible host has. Hidden hosts do not exist: they are
    /// neither found nor listed as candidates of an ambiguous label.
    pub(crate) async fn resolve(&self, host: &str) -> KResult<Host> {
        let visible: Vec<Host> = self
            .hosts
            .hosts()
            .await?
            .into_iter()
            .filter(|h| h.agent_mode != AgentMode::Hidden)
            .collect();
        let wanted = host.trim();
        if let Some(by_id) = visible
            .iter()
            .find(|h| h.id.to_string().eq_ignore_ascii_case(wanted))
        {
            return Ok(by_id.clone());
        }
        let mut matching: Vec<Host> = visible.into_iter().filter(|h| h.label == host).collect();
        match matching.len() {
            0 => Err(AgentError::NotFound(format!("host `{host}`")).into()),
            1 => Ok(matching.remove(0)),
            _ => Err(AgentError::AmbiguousHost {
                what: format!("host `{host}`"),
                candidates: matching
                    .iter()
                    .map(|h| Candidate {
                        id: h.id.to_string(),
                        label: h.label.clone(),
                    })
                    .collect(),
            }
            .into()),
        }
    }

    /// [`Self::resolve`]; a failure is audited, so unknown hosts show up in the log too.
    pub(crate) async fn resolve_audited(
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
                self.gate.fail(cx, &plan, error).await
            }
        }
    }

    pub(crate) async fn facts(&self, host: &Host) -> KResult<HostFacts> {
        let groups = self.hosts.groups().await?;
        Ok(HostFacts {
            id: host.id,
            mode: host.agent_mode,
            groups: ancestors(host.group, &groups),
            tags: host.tags.clone(),
        })
    }

    /// Ids of the hosts agents may not see.
    pub(crate) async fn hidden_hosts(&self) -> KResult<Vec<HostId>> {
        Ok(self
            .hosts
            .hosts()
            .await?
            .into_iter()
            .filter(|h| h.agent_mode == AgentMode::Hidden)
            .map(|h| h.id)
            .collect())
    }

    /// A live session to `host` exists.
    pub(crate) fn connected(&self, host: HostId) -> bool {
        self.sessions
            .sessions()
            .iter()
            .any(|s| s.host == host && s.state == SessionState::Connected)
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
