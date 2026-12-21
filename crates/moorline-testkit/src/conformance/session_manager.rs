//! `session_manager`: rules: `connect` publishes `SessionState` up to `Connected` and lists the
//! session; `reuse: true` returns the live shared session (one opened with `reuse: true`),
//! `reuse: false` a new dedicated one that later `reuse: true` calls never get; `exec` returns
//! stdout, stderr and the exit code, passes stdin, cwd and env through `moorline_api::shell`,
//! fails with `Timeout { secs }` when the timeout passes, caps output with `truncated`;
//! `exec_stream` pipes stdin to stdout and `kill` ends it; shells echo commands and end on
//! `exit`; `disconnect` ends the session for everybody (`Disconnected` event, calls then fail
//! with `Disconnected` or `NotFound`); unknown hosts are `NotFound`. The commands are plain
//! POSIX, so a real server and the fake exec table answer them alike.

use super::session_exec::{exec_inputs, exec_limits, exec_output, request, streams};
use super::{EventProbe, WAIT, ok};
use bytes::Bytes;
use moorline_api::KError;
use moorline_api::event::{CoreEvent, SessionState};
use moorline_api::ids::{HostId, SessionId};
use moorline_api::ssh::{
    ConnectOptions, PtyRequest, SessionLease, SessionManager, ShellHandle, ShellInput,
};
use std::collections::BTreeMap;
use tokio::sync::broadcast;

pub(super) const SUITE: &str = "session_manager";
/// Prints `moorline-err` to stderr.
pub const STDERR_COMMAND: &str = "echo moorline-err 1>&2";
/// Prints [`BIG_OUTPUT_BYTES`] letters `a`.
pub const BIG_OUTPUT_COMMAND: &str = "head -c 100000 /dev/zero | tr '\\0' a";
pub const BIG_OUTPUT_BYTES: usize = 100_000;

pub struct SessionFixture<'a> {
    pub manager: &'a dyn SessionManager,
    pub events: &'a broadcast::Sender<CoreEvent>,
    /// A host the manager can log in to without questions.
    pub host: HostId,
}

fn opts(reuse: bool) -> ConnectOptions {
    ConnectOptions {
        reuse,
        timeout: Some(WAIT),
        initiator: None,
    }
}

/// Runs the `session_manager` suite.
pub async fn session_manager(fx: &SessionFixture<'_>) {
    let mut probe = EventProbe::new(fx.events);
    let lease = connect_and_reuse(fx, &mut probe).await;
    let id = lease.id;
    exec_output(fx.manager, id).await;
    exec_inputs(fx.manager, id).await;
    exec_limits(fx.manager, id).await;
    streams(fx.manager, id).await;
    shell(fx.manager, id).await;
    channels(fx.manager, id).await;
    disconnect(fx, id, &mut probe).await;
    let stranger = fx.manager.connect(HostId::new(), opts(false)).await;
    expect_err!(stranger, KError::NotFound(_), "{SUITE}: an unknown host");
}

async fn connect_and_reuse(fx: &SessionFixture<'_>, probe: &mut EventProbe) -> SessionLease {
    let dedicated = ok(
        fx.manager.connect(fx.host, opts(false)).await,
        "session_manager: connect",
    );
    let shared = ok(
        fx.manager.connect(fx.host, opts(true)).await,
        "session_manager: connect shared",
    );
    assert_ne!(
        shared.id, dedicated.id,
        "{SUITE}: reuse never hands out a dedicated (reuse: false) session"
    );
    ok(
        fx.manager.disconnect(dedicated.id).await,
        "session_manager: disconnect",
    );
    let lease = shared;
    let id = lease.id;
    probe
        .expect("session_manager: Connected event", |e| {
            matches!(e, CoreEvent::SessionState { session, state: SessionState::Connected, .. } if *session == id)
        })
        .await;
    let info = fx.manager.sessions().into_iter().find(|s| s.id == id);
    let info = info.unwrap_or_else(|| panic!("{SUITE}: sessions() lists a new session"));
    assert_eq!(
        (info.host, info.state),
        (fx.host, SessionState::Connected),
        "{SUITE}: session info"
    );

    let again = ok(
        fx.manager.connect(fx.host, opts(true)).await,
        "session_manager: reuse",
    );
    assert_eq!(again.id, id, "{SUITE}: reuse returns the live session");
    let other = ok(
        fx.manager.connect(fx.host, opts(false)).await,
        "session_manager: connect",
    );
    assert_ne!(other.id, id, "{SUITE}: without reuse a new session");
    ok(
        fx.manager.disconnect(other.id).await,
        "session_manager: disconnect",
    );
    lease
}

/// Output of `shell` until `needle` was seen `times` times; `Err` with what came if it ends first.
async fn read_until(shell: &mut ShellHandle, needle: &str, times: usize) -> Result<String, String> {
    let mut seen = String::new();
    while let Some(chunk) = shell.output.recv().await {
        seen.push_str(&String::from_utf8_lossy(&chunk));
        if seen.matches(needle).count() >= times {
            return Ok(seen);
        }
    }
    Err(seen)
}

fn pty() -> PtyRequest {
    PtyRequest {
        term: "xterm-256color".into(),
        cols: 80,
        rows: 24,
        pixel_width: 0,
        pixel_height: 0,
        env: BTreeMap::new(),
    }
}

async fn shell(manager: &dyn SessionManager, id: SessionId) {
    let mut handle = ok(
        manager.open_shell(id, pty()).await,
        "session_manager: open_shell",
    );
    assert_eq!(
        handle.session,
        Some(id),
        "{SUITE}: a shell names its session"
    );
    let resize = ShellInput::Resize {
        cols: 100,
        rows: 30,
        pixel_width: 0,
        pixel_height: 0,
    };
    assert!(
        handle.input.send(resize).await.is_ok(),
        "{SUITE}: a shell takes a resize"
    );
    let line = ShellInput::Data(Bytes::from_static(b"echo moorline-shell\n"));
    assert!(
        handle.input.send(line).await.is_ok(),
        "{SUITE}: a shell takes input"
    );
    // The typed line is echoed, then the command prints the word again.
    let seen = tokio::time::timeout(WAIT, read_until(&mut handle, "moorline-shell", 2)).await;
    assert!(
        matches!(seen, Ok(Ok(_))),
        "{SUITE}: the shell echoes and runs a command: {seen:?}"
    );
    let exit = ShellInput::Data(Bytes::from_static(b"exit\n"));
    assert!(
        handle.input.send(exit).await.is_ok(),
        "{SUITE}: a shell takes `exit`"
    );
    let ended = tokio::time::timeout(WAIT, handle.exit).await;
    assert!(
        matches!(ended, Ok(Ok(Some(0)))),
        "{SUITE}: `exit` ends the shell with 0: {ended:?}"
    );
}

async fn channels(manager: &dyn SessionManager, id: SessionId) {
    let missing = manager
        .open_subsystem(id, "moorline-no-such-subsystem")
        .await;
    assert!(missing.is_err(), "{SUITE}: an unknown subsystem fails");
    let forward = manager
        .request_remote_forward(id, "127.0.0.1".into(), 0)
        .await;
    let listener = ok(forward, "session_manager: remote forward");
    assert_ne!(listener.bound_port, 0, "{SUITE}: port 0 gets a real port");
    let cancelled = manager
        .cancel_remote_forward(id, "127.0.0.1".into(), listener.bound_port)
        .await;
    ok(cancelled, "session_manager: cancel_remote_forward");
}

async fn disconnect(fx: &SessionFixture<'_>, id: SessionId, probe: &mut EventProbe) {
    ok(
        fx.manager.disconnect(id).await,
        "session_manager: disconnect",
    );
    probe
        .expect("session_manager: Disconnected event", |e| {
            matches!(e, CoreEvent::SessionState { session, state: SessionState::Disconnected { .. }, .. } if *session == id)
        })
        .await;
    let listed = fx.manager.sessions().iter().any(|s| s.id == id);
    assert!(!listed, "{SUITE}: a disconnected session leaves sessions()");
    let after = fx.manager.exec(id, request("echo late")).await;
    expect_err!(
        after,
        KError::Disconnected | KError::NotFound(_),
        "{SUITE}: exec on a disconnected session"
    );
}
