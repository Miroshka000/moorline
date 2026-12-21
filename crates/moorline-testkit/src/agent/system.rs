//! `service_status`, `service_action` and `logs` on canned units and journal.

use super::FakeAgentService;
use super::host_call::HostCall;
use crate::fixtures::RemoteFacts;
use moorline_api::agent::{
    CallContext, LogSource, LogsReq, RemoteSubject, ServiceAction, ServiceActionReq, ServiceReq,
    ServiceStatus, TextResult, ToolClass, ToolName,
};
use moorline_api::{KError, KResult};

/// Journal lines `service_status` shows with a unit.
const STATUS_LOG_LINES: u32 = 10;
/// PID a fake unit gets when it starts.
const FAKE_MAIN_PID: u32 = 4242;

/// The last `lines` of `source` that contain `grep`.
pub(super) fn tail_grep(
    source: impl Iterator<Item = String>,
    lines: u32,
    grep: Option<&str>,
) -> TextResult {
    let matching: Vec<String> = source
        .filter(|line| grep.is_none_or(|g| line.contains(g)))
        .collect();
    let keep = matching.len().saturating_sub(lines as usize);
    TextResult {
        text: matching[keep..].join("\n"),
        truncated: keep > 0,
    }
}

/// Changes a unit like systemd would; returns the journal verb ("Started", "Stopped"…).
fn apply(unit: &mut ServiceStatus, action: &ServiceAction) -> &'static str {
    let set = |unit: &mut ServiceStatus, active: &str, sub: &str| {
        unit.active = active.to_owned();
        unit.sub = sub.to_owned();
    };
    match action {
        ServiceAction::Start | ServiceAction::Restart | ServiceAction::Reload => {
            set(unit, "active", "running");
            unit.main_pid = Some(unit.main_pid.unwrap_or(FAKE_MAIN_PID));
            match action {
                ServiceAction::Reload => "Reloaded",
                ServiceAction::Restart => "Restarted",
                _ => "Started",
            }
        }
        ServiceAction::Stop => {
            set(unit, "inactive", "dead");
            unit.main_pid = None;
            "Stopped"
        }
        ServiceAction::Enable => {
            unit.enabled = "enabled".to_owned();
            "Enabled"
        }
        ServiceAction::Disable => {
            unit.enabled = "disabled".to_owned();
            "Disabled"
        }
    }
}

fn status_of(facts: &RemoteFacts, unit: &str) -> KResult<ServiceStatus> {
    let mut status = facts
        .units
        .iter()
        .find(|u| u.unit == unit)
        .cloned()
        .ok_or_else(|| KError::NotFound(format!("unit {unit}")))?;
    let journal = facts
        .journal
        .iter()
        .filter(|(u, _)| u == unit)
        .map(|(_, line)| line.clone());
    status.recent_log = tail_grep(journal, STATUS_LOG_LINES, None).text;
    Ok(status)
}

impl FakeAgentService {
    pub(super) async fn unit_status(
        &self,
        cx: &CallContext,
        req: ServiceReq,
    ) -> KResult<ServiceStatus> {
        let unit = req.unit.as_str().to_owned();
        let call = HostCall::new(
            ToolName::ServiceStatus,
            &req.host,
            &unit,
            ToolClass::Read,
            RemoteSubject::Name(unit.clone()),
        );
        self.host_call(cx, call, |host| status_of(&self.remote.facts(host), &unit))
            .await
    }

    pub(super) async fn unit_action(
        &self,
        cx: &CallContext,
        req: ServiceActionReq,
    ) -> KResult<ServiceStatus> {
        let unit = req.unit.as_str().to_owned();
        let args = format!("{:?} {unit}", req.action).to_lowercase();
        let call = HostCall::new(
            ToolName::ServiceAction,
            &req.host,
            &args,
            req.action.class(),
            RemoteSubject::Name(unit.clone()),
        );
        self.host_call(cx, call, |host| {
            self.remote.with(host, |facts| {
                let entry = facts
                    .units
                    .iter_mut()
                    .find(|u| u.unit == unit)
                    .ok_or_else(|| KError::NotFound(format!("unit {unit}")))?;
                let done = apply(entry, &req.action);
                facts
                    .journal
                    .push((unit.clone(), format!("{done} {unit}.")));
                status_of(facts, &unit)
            })
        })
        .await
    }

    pub(super) async fn read_logs(&self, cx: &CallContext, req: LogsReq) -> KResult<TextResult> {
        match &req.source {
            LogSource::Journal { unit } => {
                let unit = unit.as_ref().map(|u| u.as_str().to_owned());
                let name = unit.clone().unwrap_or_default();
                let call = HostCall::new(
                    ToolName::Logs,
                    &req.host,
                    &name,
                    ToolClass::Read,
                    RemoteSubject::Name(name.clone()),
                );
                self.host_call(cx, call, |host| {
                    let journal = self.remote.facts(host).journal;
                    let lines = journal
                        .into_iter()
                        .filter(|(u, _)| unit.as_ref().is_none_or(|wanted| u == wanted))
                        .map(|(_, line)| line);
                    Ok(tail_grep(lines, req.lines, req.grep.as_deref()))
                })
                .await
            }
            LogSource::File { path } => self.file_log(cx, &req, path.as_str()).await,
        }
    }

    async fn file_log(&self, cx: &CallContext, req: &LogsReq, path: &str) -> KResult<TextResult> {
        let host = self
            .resolve_audited(cx, ToolName::Logs, &req.host, path)
            .await?;
        let plan = super::plan::CallPlan::new(ToolName::Logs, path);
        let plan = self
            .on_host(
                cx,
                plan,
                &host,
                ToolClass::Read,
                RemoteSubject::Path(path.to_owned()),
            )
            .await?;
        let pass = self.gate.authorize(cx, &plan).await?;
        let result = async {
            let data = self
                .remote_fs(cx, &host)
                .await?
                .read_range(path, 0, u64::from(u32::MAX))
                .await?;
            let text = String::from_utf8_lossy(&data);
            Ok(tail_grep(
                text.lines().map(str::to_owned),
                req.lines,
                req.grep.as_deref(),
            ))
        }
        .await;
        self.gate.finish(cx, &plan, pass, result).await
    }
}
