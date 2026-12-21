use moorline_api::ids::HostId;
use moorline_api::sftp::{Endpoint, TransferSpec};

/// What reached a backend.
#[derive(Debug, Clone)]
pub enum Touch {
    /// A connection or an SFTP read: changes nothing.
    Look(Option<HostId>),
    /// A command line as the agent built it.
    Command {
        host: Option<HostId>,
        line: String,
    },
    /// A file written, moved or removed; a forward, shell or channel opened or closed.
    Change {
        host: Option<HostId>,
        what: &'static str,
    },
    Transfer {
        spec: TransferSpec,
    },
}

impl Touch {
    /// Where it acts (a transfer: its destination).
    pub fn host(&self) -> Option<HostId> {
        match self {
            Touch::Look(host) | Touch::Command { host, .. } | Touch::Change { host, .. } => *host,
            Touch::Transfer { spec } => remote_host(&spec.destination),
        }
    }

    /// Every host it reaches.
    pub fn hosts(&self) -> Vec<HostId> {
        match self {
            Touch::Transfer { spec } => [&spec.source, &spec.destination]
                .into_iter()
                .filter_map(remote_host)
                .collect(),
            other => other.host().into_iter().collect(),
        }
    }

    /// It runs or changes something.
    pub fn acts(&self) -> bool {
        !matches!(self, Touch::Look(_))
    }
}

/// The host of a remote end; `None` for this machine.
pub(super) fn remote_host(end: &Endpoint) -> Option<HostId> {
    match end {
        Endpoint::Remote { host, .. } => Some(*host),
        Endpoint::Local { .. } => None,
    }
}
