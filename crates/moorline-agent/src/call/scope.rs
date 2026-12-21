//! A call cancelled before the gate decided it (while its host was resolved, its paths walked,
//! its session opened) is audited too. The gate takes the audit over as soon as it writes a
//! record or starts deciding; from then on its own guards record a cancel.

use super::cancel::CancelRecord;
use chrono::Utc;
use moorline_api::agent::{CallContext, ToolName};
use moorline_api::model::{AuditOutcome, NewAuditEntry};
use moorline_api::store::AuditLog;
use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

tokio::task_local! {
    /// True once the gate audits the current call itself.
    static HANDED_OVER: Arc<AtomicBool>;
}

/// Runs one tool call. Dropped (IPC `Cancel`) before the gate took it over, it writes a
/// `Cancelled` record of the tool.
pub async fn audited_call<T>(
    audit: Arc<dyn AuditLog>,
    cx: &CallContext,
    tool: ToolName,
    call: impl Future<Output = T>,
) -> T {
    let handed_over = Arc::new(AtomicBool::new(false));
    let record = NewAuditEntry {
        at: Utc::now(),
        client: cx.client.clone(),
        tool: tool.as_str().to_owned(),
        hosts: Vec::new(),
        args_summary: String::new(),
        outcome: AuditOutcome::Cancelled,
    };
    let mut early = EarlyCancel {
        record: CancelRecord::new(audit, record),
        handed_over: Arc::clone(&handed_over),
    };
    let result = HANDED_OVER.scope(handed_over, call).await;
    early.record.disarm();
    result
}

/// The gate audits the current call from here on.
pub fn hand_over() {
    // Outside `audited_call` (a test of the gate alone) there is nobody to hand over from.
    let _outside_a_call = HANDED_OVER.try_with(|flag| flag.store(true, Ordering::Release));
}

/// Writes its record on drop unless the gate took the call over.
struct EarlyCancel {
    record: CancelRecord,
    handed_over: Arc<AtomicBool>,
}

impl Drop for EarlyCancel {
    fn drop(&mut self) {
        if self.handed_over.load(Ordering::Acquire) {
            self.record.disarm();
        }
    }
}
