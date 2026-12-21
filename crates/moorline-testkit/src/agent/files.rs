//! `fs_list`, `fs_read`, `fs_write`, `fs_op` over the session's `RemoteFs`.

use super::FakeAgentService;
use super::plan::CallPlan;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use moorline_api::agent::{
    CallContext, FsListReq, FsListResult, FsOp, FsOpReq, FsReadReq, FsReadResult, FsWriteReq,
    MAX_FS_WRITE_BYTES, RemoteSubject, ToolClass, ToolName,
};
use moorline_api::model::Host;
use moorline_api::sftp::{FileKind, RemoteFs};
use moorline_api::{KError, KResult};
use std::sync::Arc;

/// The fake reads a file whole (fake files are small); bigger ones are cut here.
const READ_CAP_BYTES: u64 = 16 * 1024 * 1024;

impl FakeAgentService {
    pub(super) async fn remote_fs(
        &self,
        cx: &CallContext,
        host: &Host,
    ) -> KResult<Arc<dyn RemoteFs>> {
        let lease = self.session(cx, host.id).await?;
        self.gate.deps.fs.fs(lease.id).await
    }

    pub(super) async fn list_dir(&self, cx: &CallContext, req: FsListReq) -> KResult<FsListResult> {
        let path = req.path.as_str().to_owned();
        let host = self
            .resolve_audited(cx, ToolName::FsList, &req.host, &path)
            .await?;
        let plan = CallPlan::new(ToolName::FsList, &path);
        let plan = self
            .on_host(
                cx,
                plan,
                &host,
                ToolClass::Read,
                RemoteSubject::Path(path.clone()),
            )
            .await?;
        let pass = self.gate.authorize(cx, &plan).await?;
        let result = async {
            let mut entries = self.remote_fs(cx, &host).await?.list(&path).await?;
            entries.retain(|e| req.show_hidden || !e.name.starts_with('.'));
            entries.sort_by(|a, b| a.name.cmp(&b.name));
            let start = req
                .cursor
                .as_deref()
                .and_then(|c| c.parse::<usize>().ok())
                .unwrap_or(0);
            let end = start.saturating_add(req.limit as usize).min(entries.len());
            let next_cursor = (end < entries.len()).then(|| end.to_string());
            let entries = entries
                .get(start..end)
                .map(<[_]>::to_vec)
                .unwrap_or_default();
            Ok(FsListResult {
                path: path.clone(),
                entries,
                next_cursor,
            })
        }
        .await;
        self.gate.finish(cx, &plan, pass, result).await
    }

    pub(super) async fn read_file(
        &self,
        cx: &CallContext,
        req: FsReadReq,
    ) -> KResult<FsReadResult> {
        let path = req.path.as_str().to_owned();
        let host = self
            .resolve_audited(cx, ToolName::FsRead, &req.host, &path)
            .await?;
        let plan = CallPlan::new(ToolName::FsRead, &path);
        let plan = self
            .on_host(
                cx,
                plan,
                &host,
                ToolClass::Read,
                RemoteSubject::Path(path.clone()),
            )
            .await?;
        let pass = self.gate.authorize(cx, &plan).await?;
        let result = async {
            let fs = self.remote_fs(cx, &host).await?;
            let data = fs.read_range(&path, 0, READ_CAP_BYTES).await?;
            Ok(super::read_lines::page(&path, &data, &req))
        }
        .await;
        self.gate.finish(cx, &plan, pass, result).await
    }

    pub(super) async fn write_file(&self, cx: &CallContext, req: FsWriteReq) -> KResult<()> {
        let path = req.path.as_str().to_owned();
        let args = format!("{path} ({} bytes)", req.content.len());
        let host = self
            .resolve_audited(cx, ToolName::FsWrite, &req.host, &args)
            .await?;
        let plan = CallPlan::new(ToolName::FsWrite, &args);
        let plan = self
            .on_host(
                cx,
                plan,
                &host,
                req.class(),
                RemoteSubject::Path(path.clone()),
            )
            .await?;
        let pass = self.gate.authorize(cx, &plan).await?;
        let result = async {
            let data = if req.is_base64 {
                STANDARD
                    .decode(&req.content)
                    .map_err(|e| KError::Invalid(format!("content: {e}")))?
            } else {
                req.content.clone().into_bytes()
            };
            if data.len() as u64 > MAX_FS_WRITE_BYTES {
                return Err(KError::Invalid(format!(
                    "content is over {MAX_FS_WRITE_BYTES} bytes"
                )));
            }
            let fs = self.remote_fs(cx, &host).await?;
            if req.create_dirs {
                let parent = path
                    .rsplit_once('/')
                    .map_or("/", |(p, _)| if p.is_empty() { "/" } else { p });
                fs.mkdir(parent, true).await?;
            }
            fs.write_file(
                &path,
                Bytes::from(data),
                req.mode,
                req.expect_sha256.clone(),
            )
            .await
        }
        .await;
        self.gate.finish(cx, &plan, pass, result).await
    }

    pub(super) async fn file_op(&self, cx: &CallContext, req: FsOpReq) -> KResult<()> {
        let args = format!("{:?}", req.op);
        let host = self
            .resolve_audited(cx, ToolName::FsOp, &req.host, &args)
            .await?;
        let mut plan = CallPlan::new(ToolName::FsOp, &args);
        let fs = self.remote_fs(cx, &host).await;
        let fs = self.gate.audited(cx, &plan, fs).await?;
        let mut class = req.op.class();
        let paths: Vec<String> = match &req.op {
            FsOp::Rename { from, to } => {
                // Moving a folder into place counts as running code (see `FsOp::class`).
                if fs
                    .stat(from.as_str())
                    .await
                    .is_ok_and(|e| e.kind == FileKind::Dir)
                {
                    class = ToolClass::Exec;
                }
                vec![from.as_str().to_owned(), to.as_str().to_owned()]
            }
            FsOp::Mkdir { path, .. } | FsOp::Remove { path, .. } | FsOp::Chmod { path, .. } => {
                vec![path.as_str().to_owned()]
            }
        };
        for path in paths {
            plan = self
                .on_host(cx, plan, &host, class, RemoteSubject::Path(path))
                .await?;
        }
        let pass = self.gate.authorize(cx, &plan).await?;
        let result = match &req.op {
            FsOp::Mkdir { path, recursive } => fs.mkdir(path.as_str(), *recursive).await,
            FsOp::Remove { path, recursive } => fs.remove(path.as_str(), *recursive).await,
            FsOp::Rename { from, to } => fs.rename(from.as_str(), to.as_str()).await,
            FsOp::Chmod { path, mode } => fs.chmod(path.as_str(), *mode).await,
        };
        self.gate.finish(cx, &plan, pass, result).await
    }
}
