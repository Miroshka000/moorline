//! A tool call described for the gate: policy parts, touched hosts and the approval text.

use moorline_api::agent::{CallPart, HostFacts, LocalPathKind, RemoteSubject, ToolClass, ToolName};
use moorline_api::model::Host;

#[derive(Debug, Clone)]
pub(super) struct CallPlan {
    pub(super) tool: ToolName,
    pub(super) parts: Vec<CallPart>,
    pub(super) hosts: Vec<Host>,
    pub(super) local_paths: Vec<String>,
    /// The strictest class among the remote parts.
    pub(super) class: ToolClass,
    pub(super) summary: String,
    /// What the approval bar shows in full: the exact command or path.
    pub(super) detail: String,
    pub(super) args_summary: String,
}

impl CallPlan {
    /// A call with no parts yet; `args` is what the audit log and the approval show.
    pub(super) fn new(tool: ToolName, args: impl Into<String>) -> Self {
        let args = args.into();
        Self {
            tool,
            parts: Vec::new(),
            hosts: Vec::new(),
            local_paths: Vec::new(),
            class: ToolClass::Read,
            summary: tool.as_str().to_owned(),
            detail: args.clone(),
            args_summary: args,
        }
    }

    /// One action on a host.
    pub(super) fn remote(
        mut self,
        host: &Host,
        facts: HostFacts,
        class: ToolClass,
        subject: RemoteSubject,
    ) -> Self {
        self.class = self.class.max(class);
        self.parts.push(CallPart::Remote {
            host: facts,
            class,
            subject,
            entries: Vec::new(),
        });
        if !self.hosts.iter().any(|known| known.id == host.id) {
            self.hosts.push(host.clone());
        }
        self.summary = format!("{} on {}", self.tool, self.host_labels());
        self
    }

    /// A file on this machine; the fake does not canonicalize, it only turns `\` into `/`.
    pub(super) fn local(mut self, path: &str) -> Self {
        let path = path.replace('\\', "/");
        self.local_paths.push(path.clone());
        self.parts.push(CallPart::Local {
            path,
            kind: LocalPathKind::Regular,
            entries: Vec::new(),
        });
        self
    }

    fn host_labels(&self) -> String {
        self.hosts
            .iter()
            .map(|host| host.label.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    }
}
