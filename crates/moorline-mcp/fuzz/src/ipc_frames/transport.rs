//! The client end of the app's socket (Unix) or named pipe (Windows), one per conversation.

use moorline_mcp::ipc::IpcEndpoint;
use std::path::Path;
#[cfg(windows)]
use std::time::Duration;

/// Tries to open the pipe while the server re-arms it after the last connection.
#[cfg(windows)]
const CONNECT_TRIES: u32 = 50;

#[cfg(unix)]
pub(super) fn endpoint(dir: &Path, _generation: u32) -> IpcEndpoint {
    IpcEndpoint::at(dir.join("run").join("agent.sock"))
}

#[cfg(windows)]
pub(super) fn endpoint(_dir: &Path, generation: u32) -> IpcEndpoint {
    IpcEndpoint::at(format!(
        r"\\.\pipe\moorline-i5-fuzz-{}-{generation}",
        std::process::id()
    ))
}

#[cfg(unix)]
pub(super) async fn connect(endpoint: &IpcEndpoint) -> Option<tokio::net::UnixStream> {
    tokio::net::UnixStream::connect(endpoint.as_os_str())
        .await
        .ok()
}

#[cfg(windows)]
pub(super) async fn connect(
    endpoint: &IpcEndpoint,
) -> Option<tokio::net::windows::named_pipe::NamedPipeClient> {
    let options = tokio::net::windows::named_pipe::ClientOptions::new();
    for _ in 0..CONNECT_TRIES {
        if let Ok(client) = options.open(endpoint.as_os_str()) {
            return Some(client);
        }
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
    None
}
