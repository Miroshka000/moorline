use crate::call::CallPlan;
use crate::service::AgentServiceImpl;
use moorline_api::KResult;
use moorline_api::agent::{AuditTailReq, CallContext, MAX_LIST_LIMIT, MAX_RESULT_BYTES, ToolName};
use moorline_api::ids::HostId;
use moorline_api::model::AuditEntry;

/// Pages of the log read to fill one answer once records about hidden hosts are left out.
const MAX_PAGES: usize = 20;

impl AgentServiceImpl {
    /// `audit_tail`: the newest records, without those about hidden hosts.
    pub(crate) async fn audit_tail(
        &self,
        cx: &CallContext,
        req: AuditTailReq,
    ) -> KResult<Vec<AuditEntry>> {
        let limit = req.limit.clamp(1, MAX_LIST_LIMIT) as usize;
        let plan = CallPlan::new(ToolName::AuditTail, limit.to_string());
        let ticket = self.gate.pass(cx, &plan);
        let result = match self.hidden_hosts().await {
            Ok(hidden) => self.visible_records(limit, &hidden).await,
            Err(error) => Err(error),
        };
        self.gate.finish(cx, &plan, ticket, result).await
    }

    async fn visible_records(&self, limit: usize, hidden: &[HostId]) -> KResult<Vec<AuditEntry>> {
        let mut found: Vec<AuditEntry> = Vec::new();
        let mut size = 0;
        let mut before = None;
        for _ in 0..MAX_PAGES {
            let page = self.gate.audit.tail(limit, before).await?;
            let Some(oldest) = page.last() else {
                break;
            };
            before = Some(oldest.seq);
            let last_page = page.len() < limit;
            for entry in page {
                if entry.record.hosts.iter().any(|h| hidden.contains(h)) {
                    continue;
                }
                size += serde_json::to_string(&entry).map_or(0, |json| json.len() + 1);
                if found.len() == limit || (size > MAX_RESULT_BYTES && !found.is_empty()) {
                    return Ok(found);
                }
                found.push(entry);
            }
            if last_page {
                break;
            }
        }
        Ok(found)
    }
}
