//! The common shape of a one-host tool: resolve, one policy part, authorize, act over a session,
//! audit.

use super::FakeAgentService;
use super::plan::CallPlan;
use moorline_api::KResult;
use moorline_api::agent::{CallContext, RemoteSubject, ToolClass, ToolName};
use moorline_api::model::Host;

pub(super) struct HostCall<'a> {
    tool: ToolName,
    host: &'a str,
    args: String,
    class: ToolClass,
    subject: RemoteSubject,
}

impl<'a> HostCall<'a> {
    pub(super) fn new(
        tool: ToolName,
        host: &'a str,
        args: &str,
        class: ToolClass,
        subject: RemoteSubject,
    ) -> Self {
        Self {
            tool,
            host,
            args: args.to_owned(),
            class,
            subject,
        }
    }
}

impl FakeAgentService {
    pub(super) async fn host_call<T>(
        &self,
        cx: &CallContext,
        call: HostCall<'_>,
        act: impl FnOnce(&Host) -> KResult<T>,
    ) -> KResult<T> {
        let host = self
            .resolve_audited(cx, call.tool, call.host, &call.args)
            .await?;
        let plan = CallPlan::new(call.tool, &call.args);
        let plan = self
            .on_host(cx, plan, &host, call.class, call.subject)
            .await?;
        let pass = self.gate.authorize(cx, &plan).await?;
        // Like the real tools, the work happens over a session to the host.
        let result = match self.session(cx, host.id).await {
            Ok(_lease) => act(&host),
            Err(error) => Err(error),
        };
        self.gate.finish(cx, &plan, pass, result).await
    }
}
