use super::read_page::read_page;
use super::{PathCall, PathPart};
use crate::call::CallPlan;
use crate::remote::LastLink;
use crate::service::AgentServiceImpl;
use moorline_api::KResult;
use moorline_api::agent::{CallContext, FsReadReq, FsReadResult, ToolClass, ToolName};

impl AgentServiceImpl {
    /// `fs_read`: a page of lines of a remote file, read over SFTP.
    pub(crate) async fn fs_read(&self, cx: &CallContext, req: FsReadReq) -> KResult<FsReadResult> {
        let tool = ToolName::FsRead;
        let path = req.path.as_str();
        let host = self.resolve_audited(cx, tool, &req.host, path).await?;
        let plan = CallPlan::new(tool, path);
        let part = PathPart {
            path,
            last: LastLink::Follow,
            class: ToolClass::Read,
        };
        let PathCall {
            plan,
            ticket,
            connected,
            real,
        } = self.authorize_path(cx, plan, &host, part).await?;
        let result = read_page(connected.fs.as_ref(), &real, &req).await;
        self.gate.finish(cx, &plan, ticket, result).await
    }
}
