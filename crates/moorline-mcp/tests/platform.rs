//! What the operating system enforces: on Unix a 0600 socket in a 0700 directory; on Windows a
//! pipe name that nobody, Moorline or not, can hold at the same time as the server.

mod common;

use common::*;
#[cfg(windows)]
use moorline_api::KError;
use moorline_mcp::ipc::IpcClient;
#[cfg(windows)]
use moorline_mcp::ipc::IpcServer;
use moorline_testkit::FakeCore;

#[cfg(unix)]
#[tokio::test]
async fn the_socket_and_its_directory_are_private() {
    use std::os::unix::fs::MetadataExt;
    let sandbox = Sandbox::new();
    let (token, _) = sandbox.token().await;
    let core = FakeCore::builder().build();
    let served = Served::start(&sandbox, &token, &core, false).await;
    let socket = std::path::Path::new(sandbox.endpoint.as_os_str());
    assert_eq!(std::fs::metadata(socket).unwrap().mode() & 0o777, 0o600);
    let dir = socket.parent().unwrap();
    assert_eq!(std::fs::metadata(dir).unwrap().mode() & 0o777, 0o700);
    served.shut_down().await;
    assert!(!socket.exists(), "the socket file goes with the server");
}

#[cfg(unix)]
#[tokio::test]
async fn a_socket_left_by_a_crash_is_replaced() {
    let sandbox = Sandbox::new();
    let socket = std::path::PathBuf::from(sandbox.endpoint.as_os_str());
    std::fs::create_dir_all(socket.parent().unwrap()).unwrap();
    drop(std::os::unix::net::UnixListener::bind(&socket).unwrap());
    assert!(socket.exists(), "a dead socket file stays behind");
    let (token, _) = sandbox.token().await;
    let core = FakeCore::builder().build();
    let served = Served::start(&sandbox, &token, &core, false).await;
    IpcClient::connect(&sandbox.endpoint, &token, &identity("t"))
        .await
        .unwrap();
    served.shut_down().await;
}

#[cfg(windows)]
#[tokio::test]
async fn a_second_server_on_the_same_pipe_name_does_not_start() {
    let sandbox = Sandbox::new();
    let (token, _) = sandbox.token().await;
    let squatter = tokio::net::windows::named_pipe::ServerOptions::new()
        .first_pipe_instance(true)
        .create(sandbox.endpoint.as_os_str())
        .unwrap();
    let refused = IpcServer::bind(config(&sandbox, &token, true)).await;
    assert!(
        matches!(refused, Err(KError::Conflict(_))),
        "{:?}",
        refused.err()
    );
    drop(squatter);

    let core = FakeCore::builder().build();
    let first = Served::start(&sandbox, &token, &core, true).await;
    let second = IpcServer::bind(config(&sandbox, &token, true)).await;
    assert!(
        matches!(second, Err(KError::Conflict(_))),
        "{:?}",
        second.err()
    );
    IpcClient::connect(&sandbox.endpoint, &token, &identity("t"))
        .await
        .unwrap();
    first.shut_down().await;
}
