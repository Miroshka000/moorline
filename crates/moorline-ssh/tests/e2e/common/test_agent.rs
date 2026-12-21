//! An ssh-agent for tests (russh's agent server) on a fresh named pipe or Unix socket, so the
//! system-agent code is tested without touching the user's own agent.

use russh::keys::PrivateKey;
use russh::keys::agent::client::AgentClient;
use std::path::PathBuf;

/// Starts an agent holding `keys`; returns where it listens.
pub async fn start(keys: &[PrivateKey]) -> PathBuf {
    let path = listen().await;
    let mut client = connect(&path).await;
    for key in keys {
        client.add_identity(key, &[]).await.unwrap();
    }
    path
}

#[cfg(windows)]
async fn listen() -> PathBuf {
    use tokio::net::windows::named_pipe::ServerOptions;
    let name = format!(r"\\.\pipe\p1-test-agent-{}", uuid::Uuid::new_v4().simple());
    let first = ServerOptions::new()
        .first_pipe_instance(true)
        .create(&name)
        .unwrap();
    let pipe_name = name.clone();
    let connections = futures::stream::unfold(first, move |server| {
        let name = pipe_name.clone();
        async move {
            server.connect().await.ok()?;
            let next = ServerOptions::new().create(&name).ok()?;
            Some((Ok(server), next))
        }
    });
    tokio::spawn(russh::keys::agent::server::serve(Box::pin(connections), ()));
    PathBuf::from(name)
}

#[cfg(unix)]
async fn listen() -> PathBuf {
    let dir = tempfile::tempdir().unwrap().keep();
    let path = dir.join("agent.sock");
    let listener = tokio::net::UnixListener::bind(&path).unwrap();
    let connections = futures::stream::unfold(listener, |listener| async move {
        let (stream, _) = listener.accept().await.ok()?;
        Some((Ok(stream), listener))
    });
    tokio::spawn(russh::keys::agent::server::serve(Box::pin(connections), ()));
    path
}

#[cfg(windows)]
async fn connect(
    path: &std::path::Path,
) -> AgentClient<tokio::net::windows::named_pipe::NamedPipeClient> {
    AgentClient::connect_named_pipe(path.as_os_str())
        .await
        .unwrap()
}

#[cfg(unix)]
async fn connect(path: &std::path::Path) -> AgentClient<tokio::net::UnixStream> {
    AgentClient::connect_uds(path).await.unwrap()
}
