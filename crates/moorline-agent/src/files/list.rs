use super::{PathCall, PathPart};
use crate::call::CallPlan;
use crate::remote::LastLink;
use crate::service::AgentServiceImpl;
use moorline_api::KResult;
use moorline_api::agent::{
    CallContext, FsListReq, FsListResult, MAX_LIST_LIMIT, MAX_RESULT_BYTES, ToolClass, ToolName,
};
use moorline_api::sftp::{FileEntry, RemoteFs};

impl AgentServiceImpl {
    /// `fs_list`: one page of a remote folder, sorted by name; the cursor is the last name.
    pub(crate) async fn fs_list(&self, cx: &CallContext, req: FsListReq) -> KResult<FsListResult> {
        let tool = ToolName::FsList;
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
        let result = list_page(connected.fs.as_ref(), &real, &req).await;
        self.gate.finish(cx, &plan, ticket, result).await
    }
}

async fn list_page(fs: &dyn RemoteFs, path: &str, req: &FsListReq) -> KResult<FsListResult> {
    let mut entries: Vec<FileEntry> = fs
        .list(path)
        .await?
        .into_iter()
        .filter(|e| req.show_hidden || !e.name.starts_with('.'))
        .filter(|e| {
            req.cursor
                .as_deref()
                .is_none_or(|after| e.name.as_str() > after)
        })
        .collect();
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    let limit = req.limit.clamp(1, MAX_LIST_LIMIT) as usize;
    let mut page = Vec::new();
    let mut size = 0;
    for entry in entries.iter().take(limit) {
        size += serde_json::to_string(entry).map_or(0, |json| json.len() + 1);
        if size > MAX_RESULT_BYTES && !page.is_empty() {
            break;
        }
        page.push(entry.clone());
    }
    let next_cursor = (page.len() < entries.len())
        .then(|| page.last().map(|e| e.name.clone()))
        .flatten();
    Ok(FsListResult {
        path: path.to_owned(),
        entries: page,
        next_cursor,
    })
}
