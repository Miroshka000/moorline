use super::unit_parse::{UNIT_PROPERTIES, parse_show};
use crate::call::CallPlan;
use crate::output::grep_tail;
use crate::service::{AgentServiceImpl, SHORT_OUTPUT_BYTES, succeeded};
use moorline_api::KResult;
use moorline_api::agent::{
    CallContext, RemoteSubject, ServiceAction, ServiceActionReq, ServiceReq, ServiceStatus,
    ToolClass, ToolName,
};
use moorline_api::ids::HostId;
use moorline_api::shell::SystemdUnit;

/// Journal lines `service_status` shows with a unit.
const STATUS_LOG_LINES: u32 = 10;

impl AgentServiceImpl {
    /// `service_status`: `systemctl show` and the unit's recent journal.
    pub(crate) async fn service_status(
        &self,
        cx: &CallContext,
        req: ServiceReq,
    ) -> KResult<ServiceStatus> {
        let tool = ToolName::ServiceStatus;
        let unit = req.unit.as_str();
        let host = self.resolve_audited(cx, tool, &req.host, unit).await?;
        let plan = CallPlan::new(tool, unit);
        let subject = RemoteSubject::Name(unit.to_owned());
        let plan = self
            .on_host(cx, plan, &host, ToolClass::Read, subject, Vec::new())
            .await?;
        let ticket = self.gate.authorize(cx, &plan).await?;
        let result = self.unit_status(cx, host.id, &req.unit).await;
        self.gate.finish(cx, &plan, ticket, result).await
    }

    /// `service_action`: start, stop, restart, reload, enable or disable a unit, then its status.
    pub(crate) async fn service_action(
        &self,
        cx: &CallContext,
        req: ServiceActionReq,
    ) -> KResult<ServiceStatus> {
        let tool = ToolName::ServiceAction;
        let unit = req.unit.as_str();
        let verb = action_verb(&req.action);
        let args = format!("systemctl {verb} {unit}");
        let host = self.resolve_audited(cx, tool, &req.host, &args).await?;
        let plan = CallPlan::new(tool, args);
        let subject = RemoteSubject::Name(unit.to_owned());
        let plan = self
            .on_host(cx, plan, &host, req.action.class(), subject, Vec::new())
            .await?;
        let ticket = self.gate.authorize(cx, &plan).await?;
        let result = async {
            let words = ["systemctl", "--no-ask-password", verb, unit];
            let output = self
                .run_words(cx, host.id, &words, None, SHORT_OUTPUT_BYTES)
                .await?;
            succeeded(output, &format!("systemctl {verb}"))?;
            self.unit_status(cx, host.id, &req.unit).await
        }
        .await;
        self.gate.finish(cx, &plan, ticket, result).await
    }

    async fn unit_status(
        &self,
        cx: &CallContext,
        host: HostId,
        unit: &SystemdUnit,
    ) -> KResult<ServiceStatus> {
        let show = [
            "systemctl",
            "show",
            "--no-pager",
            UNIT_PROPERTIES,
            unit.as_str(),
        ];
        let output = self
            .run_words(cx, host, &show, None, SHORT_OUTPUT_BYTES)
            .await?;
        let mut status = parse_show(&succeeded(output, "systemctl")?.stdout, unit.as_str())?;
        let lines = STATUS_LOG_LINES.to_string();
        let journal = [
            "journalctl",
            "--quiet",
            "--no-pager",
            "-o",
            "short-iso",
            "-n",
            &lines,
            "-u",
            unit.as_str(),
        ];
        let log = self
            .run_words(cx, host, &journal, None, SHORT_OUTPUT_BYTES)
            .await
            .and_then(|output| succeeded(output, "journalctl"));
        match log {
            Ok(output) => {
                status.recent_log = grep_tail(&output.stdout, STATUS_LOG_LINES, None, false).text;
            }
            // The log is a bonus: a unit without one, or no journal access, still has a status.
            Err(error) => tracing::debug!(%error, "no recent log for a unit"),
        }
        Ok(status)
    }
}

fn action_verb(action: &ServiceAction) -> &'static str {
    match action {
        ServiceAction::Start => "start",
        ServiceAction::Stop => "stop",
        ServiceAction::Restart => "restart",
        ServiceAction::Reload => "reload",
        ServiceAction::Enable => "enable",
        ServiceAction::Disable => "disable",
    }
}
