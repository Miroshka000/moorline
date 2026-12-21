use super::status_parse::parse_status;
use crate::call::CallPlan;
use crate::service::{AgentServiceImpl, SHORT_OUTPUT_BYTES};
use moorline_api::KResult;
use moorline_api::agent::{CallContext, HostReq, HostStatus, RemoteSubject, ToolClass, ToolName};
use moorline_api::model::Host;

/// One line of POSIX sh that prints the facts `host_status` reports, each section after an
/// `@name` line. Every probe may fail on its own (no `/proc` on macOS, no docker).
const STATUS_SCRIPT: &str = "echo @os; cat /etc/os-release 2>/dev/null || sw_vers 2>/dev/null; \
     echo @kernel; uname -sr 2>/dev/null; \
     echo @uptime; cat /proc/uptime 2>/dev/null || sysctl -n kern.boottime 2>/dev/null; \
     echo @load; cat /proc/loadavg 2>/dev/null || sysctl -n vm.loadavg 2>/dev/null; \
     echo @cpus; getconf _NPROCESSORS_ONLN 2>/dev/null || nproc 2>/dev/null; \
     echo @mem; cat /proc/meminfo 2>/dev/null; \
     echo @df; df -kP 2>/dev/null; \
     echo @docker; command -v docker 2>/dev/null; \
     echo @systemd; [ -d /run/systemd/system ] && command -v systemctl 2>/dev/null; \
     echo @end";

/// The words of the status command: the script run by `/bin/sh`, whatever the login shell.
pub fn status_words() -> [&'static str; 3] {
    ["/bin/sh", "-c", STATUS_SCRIPT]
}

impl AgentServiceImpl {
    /// `host_status`: OS, uptime, load, memory, disks and whether docker and systemd exist.
    pub(crate) async fn host_status(&self, cx: &CallContext, req: HostReq) -> KResult<HostStatus> {
        let tool = ToolName::HostStatus;
        let host = self.resolve_audited(cx, tool, &req.host, &req.host).await?;
        let plan = CallPlan::new(tool, &host.label);
        let subject = RemoteSubject::Name(String::new());
        let plan = self
            .on_host(cx, plan, &host, ToolClass::Read, subject, Vec::new())
            .await?;
        let ticket = self.gate.authorize(cx, &plan).await?;
        let result = self.probe(cx, &host).await;
        self.gate.finish(cx, &plan, ticket, result).await
    }

    async fn probe(&self, cx: &CallContext, host: &Host) -> KResult<HostStatus> {
        let output = self
            .run_words(cx, host.id, &status_words(), None, SHORT_OUTPUT_BYTES)
            .await?;
        // A probe that fails leaves its field empty; the rest is still worth reporting.
        Ok(parse_status(self.summary(host), &output.stdout))
    }
}
