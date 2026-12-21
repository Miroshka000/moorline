use super::transport;
use moorline_api::KResult;
use std::ffi::{OsStr, OsString};
use std::fmt;

/// Where the app listens for bridges: a Unix socket path or a Windows pipe name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IpcEndpoint(OsString);

impl IpcEndpoint {
    /// This user's endpoint (see `moorline_api::ipc`): `$XDG_RUNTIME_DIR/moorline/agent.sock`
    /// (without `XDG_RUNTIME_DIR`: `<tmp>/moorline-<uid>/agent.sock`), on macOS
    /// `~/Library/Application Support/moorline/agent.sock`, on Windows
    /// `\\.\pipe\moorline-agent-<user SID>`.
    pub fn for_current_user() -> KResult<Self> {
        transport::default_endpoint_name().map(Self)
    }

    /// An explicit socket path or pipe name: tests and the bridge's `--endpoint`.
    pub fn at(name: impl Into<OsString>) -> Self {
        Self(name.into())
    }

    /// The socket path or pipe name.
    pub fn as_os_str(&self) -> &OsStr {
        &self.0
    }
}

impl fmt::Display for IpcEndpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.to_string_lossy())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::ipc::{PIPE_NAME_PREFIX, SOCKET_FILE_NAME};

    #[test]
    fn the_default_endpoint_is_per_user() {
        let endpoint = IpcEndpoint::for_current_user().unwrap().to_string();
        if cfg!(windows) {
            let sid = endpoint.strip_prefix(PIPE_NAME_PREFIX).unwrap();
            assert!(sid.starts_with("S-1-"), "{endpoint}");
        } else {
            assert!(endpoint.ends_with(SOCKET_FILE_NAME), "{endpoint}");
            assert!(endpoint.contains("moorline"), "{endpoint}");
        }
    }
}
