use super::file_tail::{TailQuery, tail_file};
use super::since::{journal_since, since_time};
use crate::call::CallPlan;
use crate::files::{PathCall, PathPart};
use crate::output::{DEFAULT_LOG_SCAN_LINES, grep_tail};
use crate::remote::LastLink;
use crate::service::{AgentServiceImpl, succeeded};
use chrono::Utc;
use moorline_api::KResult;
use moorline_api::agent::{
    CallContext, LogSource, LogsReq, RemoteSubject, TextResult, ToolClass, ToolName,
};
use moorline_api::model::Host;
use moorline_api::shell::SystemdUnit;

/// Output kept from `journalctl` before the tail and grep are applied here.
const JOURNAL_OUTPUT_BYTES: usize = 16 * 1024 * 1024;

impl AgentServiceImpl {
    /// `logs`: the journal (of one unit or all) through `journalctl`, or a log file over SFTP.
    pub(crate) async fn logs(&self, cx: &CallContext, req: LogsReq) -> KResult<TextResult> {
        let tool = ToolName::Logs;
        match &req.source {
            LogSource::Journal { unit } => {
                let name = unit.as_ref().map(SystemdUnit::as_str).unwrap_or_default();
                let host = self.resolve_audited(cx, tool, &req.host, name).await?;
                let plan = CallPlan::new(tool, format!("journal {name}"));
                let subject = RemoteSubject::Name(name.to_owned());
                let plan = self
                    .on_host(cx, plan, &host, ToolClass::Read, subject, Vec::new())
                    .await?;
                let ticket = self.gate.authorize(cx, &plan).await?;
                let result = self.journal(cx, &host, unit.as_ref(), &req).await;
                self.gate.finish(cx, &plan, ticket, result).await
            }
            LogSource::File { path } => {
                let path = path.as_str();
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
                let query = TailQuery {
                    count: req.lines,
                    grep: req.grep.as_deref(),
                    since: req.since.as_ref().and_then(|s| since_time(s, Utc::now())),
                };
                let result = tail_file(connected.fs.as_ref(), &real, &query).await;
                self.gate.finish(cx, &plan, ticket, result).await
            }
        }
    }

    async fn journal(
        &self,
        cx: &CallContext,
        host: &Host,
        unit: Option<&SystemdUnit>,
        req: &LogsReq,
    ) -> KResult<TextResult> {
        let scan = if req.grep.is_some() {
            DEFAULT_LOG_SCAN_LINES.max(req.lines)
        } else {
            req.lines
        };
        let mut words: Vec<String> = [
            "journalctl",
            "--quiet",
            "--no-pager",
            "-o",
            "short-iso",
            "-n",
        ]
        .iter()
        .map(|w| (*w).to_owned())
        .collect();
        words.push(scan.to_string());
        if let Some(unit) = unit {
            words.extend(["-u".to_owned(), unit.to_string()]);
        }
        if let Some(since) = req
            .since
            .as_ref()
            .and_then(|s| journal_since(s, Utc::now()))
        {
            words.extend(["--since".to_owned(), since]);
        }
        let output = self
            .run_words(cx, host.id, &words, None, JOURNAL_OUTPUT_BYTES)
            .await?;
        let output = succeeded(output, "journalctl")?;
        Ok(grep_tail(
            &output.stdout,
            req.lines,
            req.grep.as_deref(),
            output.truncated,
        ))
    }
}
