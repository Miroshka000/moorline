use crate::local::LocalPath;
use crate::output::redacted;
use moorline_api::agent::{CallPart, HostFacts, LocalEntry, RemoteSubject, ToolClass, ToolName};
use moorline_api::model::Host;

/// One tool call as the gate sees it: the policy parts, the hosts and local files it touches,
/// and the texts of its approval request and audit record.
#[derive(Debug, Clone)]
pub struct CallPlan {
    pub tool: ToolName,
    pub parts: Vec<CallPart>,
    pub hosts: Vec<Host>,
    pub local_paths: Vec<String>,
    /// The strictest class among the parts (a local source reads, a local destination writes).
    pub class: ToolClass,
    /// One line for the approval bar, e.g. "exec on web-1".
    pub summary: String,
    /// What the approval bar shows in full: the exact command, path or payload.
    pub detail: String,
    /// What the audit log keeps: the arguments with secrets redacted.
    pub args: String,
}

impl CallPlan {
    /// A call without parts yet; `args` is both the detail and (redacted) the audit summary.
    pub fn new(tool: ToolName, args: impl Into<String>) -> Self {
        let args = args.into();
        Self {
            tool,
            parts: Vec::new(),
            hosts: Vec::new(),
            local_paths: Vec::new(),
            class: ToolClass::Read,
            summary: tool.as_str().to_owned(),
            args: redacted(&args),
            detail: args,
        }
    }

    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = detail.into();
        self
    }

    /// An action on `host`; `entries` lists what is inside a folder the call copies, removes or
    /// moves.
    pub fn remote(
        mut self,
        host: &Host,
        facts: HostFacts,
        class: ToolClass,
        subject: RemoteSubject,
        entries: Vec<String>,
    ) -> Self {
        self.class = self.class.max(class);
        self.parts.push(CallPart::Remote {
            host: facts,
            class,
            subject,
            entries,
        });
        if !self.hosts.iter().any(|known| known.id == host.id) {
            self.hosts.push(host.clone());
        }
        let labels: Vec<&str> = self.hosts.iter().map(|h| h.label.as_str()).collect();
        self.summary = format!("{} on {}", self.tool, labels.join(", "));
        self
    }

    /// A file or folder on this machine; `class` is Read for a source, Write for a destination.
    pub fn local(mut self, path: &LocalPath, entries: Vec<LocalEntry>, class: ToolClass) -> Self {
        self.class = self.class.max(class);
        self.local_paths.push(path.path.clone());
        self.parts.push(CallPart::Local {
            path: path.path.clone(),
            kind: path.kind,
            entries,
        });
        self
    }
}
