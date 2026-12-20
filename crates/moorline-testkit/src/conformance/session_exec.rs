//! The `session_manager` checks of `exec` and `exec_stream`.

use super::session_manager::{BIG_OUTPUT_COMMAND, STDERR_COMMAND, SUITE};
use super::{WAIT, ok};
use moorline_api::KError;
use moorline_api::ids::SessionId;
use moorline_api::shell::{EnvName, RemotePath};
use moorline_api::ssh::{ExecOutput, ExecRequest, SessionManager};
use std::collections::BTreeMap;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// A value with a space and a quote: env values must reach the command unchanged.
const ENV_VALUE: &str = "a b'c";
/// Output cap of the `max_output_bytes` check.
const OUTPUT_CAP: usize = 1000;

pub(super) fn request(command: &str) -> ExecRequest {
    ExecRequest {
        command: command.to_owned(),
        cwd: None,
        env: BTreeMap::new(),
        stdin: None,
        timeout_secs: Some(WAIT.as_secs()),
        pty: false,
        max_output_bytes: None,
    }
}

async fn run(manager: &dyn SessionManager, id: SessionId, req: ExecRequest) -> ExecOutput {
    let what = format!("session_manager: exec `{}`", req.command);
    ok(manager.exec(id, req).await, &what)
}

pub(super) async fn exec_output(manager: &dyn SessionManager, id: SessionId) {
    let out = run(manager, id, request("echo moorline-out")).await;
    let seen = (out.stdout.as_str(), out.stderr.as_str(), out.exit_code);
    assert_eq!(
        seen,
        ("moorline-out\n", "", Some(0)),
        "{SUITE}: stdout and exit code"
    );
    let err = run(manager, id, request(STDERR_COMMAND)).await;
    let seen = (err.stdout.as_str(), err.stderr.as_str());
    assert_eq!(seen, ("", "moorline-err\n"), "{SUITE}: stderr");
    let code = run(manager, id, request("exit 3")).await;
    assert_eq!(code.exit_code, Some(3), "{SUITE}: a non-zero exit code");
}

pub(super) async fn exec_inputs(manager: &dyn SessionManager, id: SessionId) {
    let mut stdin = request("cat");
    stdin.stdin = Some("moorline-in".into());
    assert_eq!(
        run(manager, id, stdin).await.stdout,
        "moorline-in",
        "{SUITE}: stdin"
    );
    let mut cwd = request("pwd");
    cwd.cwd = Some(ok(RemotePath::new("/tmp"), "session_manager: path"));
    assert_eq!(run(manager, id, cwd).await.stdout, "/tmp\n", "{SUITE}: cwd");
    let mut env = request("printenv MOORLINE_CONFORMANCE");
    let name = ok(
        EnvName::new("MOORLINE_CONFORMANCE"),
        "session_manager: env name",
    );
    env.env.insert(name, ENV_VALUE.into());
    let printed = run(manager, id, env).await.stdout;
    assert_eq!(
        printed,
        format!("{ENV_VALUE}\n"),
        "{SUITE}: env values arrive unchanged"
    );
}

pub(super) async fn exec_limits(manager: &dyn SessionManager, id: SessionId) {
    let mut slow = request("sleep 30");
    slow.timeout_secs = Some(1);
    let timed = tokio::time::timeout(WAIT, manager.exec(id, slow)).await;
    let timed = timed.unwrap_or_else(|_| panic!("{SUITE}: a timed-out exec returns"));
    expect_err!(
        timed,
        KError::Timeout { secs: 1 },
        "{SUITE}: exec past its timeout"
    );

    let mut big = request(BIG_OUTPUT_COMMAND);
    big.max_output_bytes = Some(OUTPUT_CAP);
    let capped = run(manager, id, big).await;
    let within = capped.truncated && capped.stdout.len() <= OUTPUT_CAP;
    assert!(
        within,
        "{SUITE}: max_output_bytes caps output and sets truncated"
    );
}

pub(super) async fn streams(manager: &dyn SessionManager, id: SessionId) {
    let cat = manager.exec_stream(id, "cat".into(), false).await;
    let mut cat = ok(cat, "session_manager: exec_stream");
    let written = cat.stdin.write_all(b"ping\n").await;
    ok(written.map_err(Into::into), "session_manager: write stdin");
    ok(
        cat.stdin.shutdown().await.map_err(Into::into),
        "session_manager: close stdin",
    );
    let mut echoed = String::new();
    let read = tokio::time::timeout(WAIT, cat.stdout.read_to_string(&mut echoed)).await;
    assert!(
        matches!(read, Ok(Ok(_))),
        "{SUITE}: exec_stream stdout ends"
    );
    assert_eq!(
        echoed, "ping\n",
        "{SUITE}: exec_stream pipes stdin to stdout"
    );
    let exit = tokio::time::timeout(WAIT, cat.exit).await;
    assert!(
        matches!(exit, Ok(Ok(Some(0)))),
        "{SUITE}: exec_stream exit code: {exit:?}"
    );

    let sleeper = manager.exec_stream(id, "sleep 30".into(), false).await;
    let sleeper = ok(sleeper, "session_manager: exec_stream");
    ok(sleeper.process.kill().await, "session_manager: kill");
    let ended = tokio::time::timeout(WAIT, sleeper.exit).await;
    assert!(ended.is_ok(), "{SUITE}: kill ends the process");
}
