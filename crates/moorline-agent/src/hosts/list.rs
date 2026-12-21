use crate::call::CallPlan;
use crate::service::AgentServiceImpl;
use moorline_api::KResult;
use moorline_api::agent::{
    AgentMode, CallContext, HostSummary, HostsListReq, MAX_LIST_LIMIT, ToolName,
};
use moorline_api::model::Host;

impl AgentServiceImpl {
    /// `hosts_list`: the visible hosts, filtered by tag and text, at most `MAX_LIST_LIMIT`.
    pub(crate) async fn list_hosts(
        &self,
        cx: &CallContext,
        req: HostsListReq,
    ) -> KResult<Vec<HostSummary>> {
        let args = [req.tag.as_deref(), req.query.as_deref()]
            .iter()
            .flatten()
            .copied()
            .collect::<Vec<_>>()
            .join(" ");
        let plan = CallPlan::new(ToolName::HostsList, args);
        let ticket = self.gate.pass(cx, &plan);
        let result = self.hosts.hosts().await.map(|hosts| {
            let query = req.query.as_deref().map(str::to_lowercase);
            hosts
                .iter()
                .filter(|h| h.agent_mode != AgentMode::Hidden)
                .filter(|h| req.tag.as_ref().is_none_or(|tag| h.tags.contains(tag)))
                .filter(|h| query.as_deref().is_none_or(|q| mentions(h, q)))
                .take(MAX_LIST_LIMIT as usize)
                .map(|h| self.summary(h))
                .collect()
        });
        self.gate.finish(cx, &plan, ticket, result).await
    }

    pub(crate) fn summary(&self, host: &Host) -> HostSummary {
        HostSummary {
            id: host.id,
            label: host.label.clone(),
            address: host.address.clone(),
            username: host.username.clone(),
            tags: host.tags.clone(),
            mode: host.agent_mode,
            connected: self.connected(host.id),
        }
    }
}

/// The label, address or a tag contains `query` (lower case).
fn mentions(host: &Host, query: &str) -> bool {
    host.label.to_lowercase().contains(query)
        || host.address.to_lowercase().contains(query)
        || host.tags.iter().any(|t| t.to_lowercase().contains(query))
}
