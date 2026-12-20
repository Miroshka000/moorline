use moorline_api::ids::HostId;

/// What a terminal view runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerminalSource {
    /// A shell on this machine: `program` (default: the login shell) in `cwd` (default: home).
    Local {
        program: Option<String>,
        cwd: Option<String>,
    },
    /// A shell on a saved host. Every tab of the host shares one SSH session.
    Host(HostId),
}

impl TerminalSource {
    /// The user's login shell in the home folder.
    pub fn local() -> Self {
        Self::Local {
            program: None,
            cwd: None,
        }
    }
}

impl From<HostId> for TerminalSource {
    fn from(host: HostId) -> Self {
        Self::Host(host)
    }
}
