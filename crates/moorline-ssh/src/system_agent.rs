//! The system SSH agent: `SSH_AUTH_SOCK` on Unix; the OpenSSH agent pipe, then Pageant, on
//! Windows. Used to log in and, raw, behind the forwarded agent.

use crate::options::SystemAgent;
use std::io;
use std::path::Path;
use std::time::Duration;

/// A connection to an agent.
pub(crate) type AgentStream = Box<dyn russh::keys::agent::client::AgentStream + Send + Unpin>;

/// How long opening the agent may take before it counts as absent.
const OPEN_TIMEOUT: Duration = Duration::from_secs(3);
/// How long the agent may take to list its keys.
pub(crate) const LIST_TIMEOUT: Duration = Duration::from_secs(5);
/// How long a signature may take: a hardware key waits for a touch.
pub(crate) const SIGN_TIMEOUT: Duration = Duration::from_secs(60);

/// The agent `setting` points at; `None` (logged) when there is none.
pub(crate) async fn connect(setting: &SystemAgent) -> Option<AgentStream> {
    let opened = match setting {
        SystemAgent::Off => return None,
        SystemAgent::Path(path) => tokio::time::timeout(OPEN_TIMEOUT, open_path(path)).await,
        SystemAgent::Auto => tokio::time::timeout(OPEN_TIMEOUT, auto()).await,
    };
    match opened {
        Ok(Ok(stream)) => Some(stream),
        Ok(Err(error)) => {
            tracing::debug!(%error, "no system agent");
            None
        }
        Err(_) => {
            tracing::debug!("the system agent did not answer in time");
            None
        }
    }
}

#[cfg(unix)]
async fn open_path(path: &Path) -> io::Result<AgentStream> {
    Ok(Box::new(tokio::net::UnixStream::connect(path).await?))
}

#[cfg(unix)]
async fn auto() -> io::Result<AgentStream> {
    let socket = std::env::var_os("SSH_AUTH_SOCK")
        .filter(|s| !s.is_empty())
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "SSH_AUTH_SOCK is not set"))?;
    open_path(Path::new(&socket)).await
}

#[cfg(windows)]
const OPENSSH_AGENT_PIPE: &str = r"\\.\pipe\openssh-ssh-agent";

#[cfg(windows)]
async fn open_path(path: &Path) -> io::Result<AgentStream> {
    use russh::keys::agent::client::AgentClient;
    let client = AgentClient::connect_named_pipe(path.as_os_str())
        .await
        .map_err(io::Error::other)?;
    Ok(client.into_inner())
}

#[cfg(windows)]
async fn auto() -> io::Result<AgentStream> {
    use russh::keys::agent::client::AgentClient;
    if let Ok(stream) = open_path(Path::new(OPENSSH_AGENT_PIPE)).await {
        return Ok(stream);
    }
    let pageant = AgentClient::connect_pageant()
        .await
        .map_err(io::Error::other)?;
    Ok(pageant.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn off_and_missing_agents_are_none() {
        assert!(connect(&SystemAgent::Off).await.is_none());
        let missing = std::env::temp_dir().join(format!("p1-no-agent-{}", uuid::Uuid::new_v4()));
        #[cfg(windows)]
        let missing = std::path::PathBuf::from(format!(
            r"\\.\pipe\{}",
            missing.file_name().unwrap().to_string_lossy()
        ));
        assert!(connect(&SystemAgent::Path(missing)).await.is_none());
    }
}
