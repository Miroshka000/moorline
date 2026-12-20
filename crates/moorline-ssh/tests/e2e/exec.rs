//! Commands: output and exit codes, signals, timeouts that stop the whole process group,
//! streams, ptys, the host's env.

use crate::common::{Rig, STEP, request, unique};
use moorline_api::KError;
use moorline_api::ids::SessionId;
use moorline_api::shell::EnvName;
use moorline_api::ssh::SessionManager;
use moorline_testkit::env::{FISH_USER, Server, TCSH_USER, TestKey, USER};
use std::time::{Duration, Instant};
use tokio::io::AsyncReadExt;

/// Processes of the test user that carry `P1_MARK=<mark>` in their environment.
async fn marked(rig: &Rig, session: SessionId, mark: &str) -> String {
    let check = format!("grep -l 'P1_MARK={mark}' /proc/[0-9]*/environ 2>/dev/null; true");
    rig.run(session, &check).await.stdout
}

/// Polls until no process carries `mark`; the processes' list when some stay.
async fn gone(rig: &Rig, session: SessionId, mark: &str) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let left = marked(rig, session, mark).await;
        if left.trim().is_empty() {
            return Ok(());
        }
        if Instant::now() > deadline {
            return Err(left);
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn output_exit_codes_and_signals() {
    let rig = Rig::new();
    let key = rig.key(TestKey::Ed25519).await;
    let host = rig.host(Server::TargetA, USER, Some(key)).await;
    let lease = rig.connect(host.id).await;
    let out = rig.run(lease.id, "echo out; echo err >&2; exit 7").await;
    assert_eq!(
        (out.stdout.as_str(), out.stderr.as_str(), out.exit_code),
        ("out\n", "err\n", Some(7))
    );
    let killed = rig.run(lease.id, "kill -TERM $$").await;
    assert_eq!(
        (killed.exit_code, killed.signal.as_deref()),
        (None, Some("TERM"))
    );
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn a_timeout_stops_the_whole_process_group_for_every_login_shell() {
    let rig = Rig::new();
    let key = rig.key(TestKey::Ed25519).await;
    for user in [USER, FISH_USER, TCSH_USER] {
        let host = rig.host(Server::TargetB, user, Some(key)).await;
        let lease = rig.connect(host.id).await;
        for command in ["sleep 600", "sleep 600 & sleep 600"] {
            let mark = unique("sleep");
            let mut req = request(command);
            req.env
                .insert(EnvName::new("P1_MARK").unwrap(), mark.clone());
            req.timeout_secs = Some(1);
            let started = Instant::now();
            let result = rig.ssh.exec(lease.id, req).await;
            assert!(
                matches!(result, Err(KError::Timeout { secs: 1 })),
                "{user}: {result:?}"
            );
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "{user}: {:?}",
                started.elapsed()
            );
            if let Err(left) = gone(&rig, lease.id, &mark).await {
                panic!("{user} `{command}`: processes left after the timeout: {left}");
            }
        }
    }
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn killing_a_stream_stops_its_process_group() {
    let rig = Rig::new();
    let key = rig.key(TestKey::Ed25519).await;
    let host = rig.host(Server::TargetA, USER, Some(key)).await;
    let lease = rig.connect(host.id).await;
    let mark = unique("stream");
    let command = format!("P1_MARK={mark} sleep 600 & P1_MARK={mark} sleep 600");
    let stream = rig.ssh.exec_stream(lease.id, command, false).await.unwrap();
    // Wait until both sleeps run, then kill.
    let deadline = Instant::now() + STEP;
    while marked(&rig, lease.id, &mark).await.lines().count() < 2 {
        assert!(Instant::now() < deadline, "the stream never started");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    stream.process.kill().await.unwrap();
    let exit = tokio::time::timeout(STEP, stream.exit).await;
    assert!(matches!(exit, Ok(Ok(None))), "killed by a signal: {exit:?}");
    gone(&rig, lease.id, &mark).await.unwrap();
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn streams_carry_stdout_and_stderr_apart() {
    let rig = Rig::new();
    let key = rig.key(TestKey::Ed25519).await;
    let host = rig.host(Server::TargetA, USER, Some(key)).await;
    let lease = rig.connect(host.id).await;
    let command = "echo to-out; echo to-err >&2; exit 4".to_owned();
    let mut stream = rig.ssh.exec_stream(lease.id, command, false).await.unwrap();
    let (mut out, mut err) = (String::new(), String::new());
    stream.stdout.read_to_string(&mut out).await.unwrap();
    stream.stderr.read_to_string(&mut err).await.unwrap();
    assert_eq!((out.as_str(), err.as_str()), ("to-out\n", "to-err\n"));
    assert_eq!(
        tokio::time::timeout(STEP, stream.exit)
            .await
            .unwrap()
            .unwrap(),
        Some(4)
    );
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn a_pty_is_there_only_when_asked_for() {
    let rig = Rig::new();
    let key = rig.key(TestKey::Ed25519).await;
    let host = rig.host(Server::TargetA, USER, Some(key)).await;
    let lease = rig.connect(host.id).await;
    let plain = rig.run(lease.id, "tty").await;
    assert_eq!(
        (plain.stdout.trim(), plain.exit_code),
        ("not a tty", Some(1))
    );
    let mut req = request("tty");
    req.pty = true;
    let with_pty = rig.ssh.exec(lease.id, req).await.unwrap();
    assert!(with_pty.stdout.starts_with("/dev/pts/"), "{with_pty:?}");
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn the_hosts_env_reaches_commands_and_shells_get_no_agent_on_exec() {
    let rig = Rig::new();
    let key = rig.key(TestKey::Ed25519).await;
    let mut host = rig.env.host(Server::TargetB, FISH_USER);
    host.identity = Some(key);
    host.agent_forwarding = true;
    host.env.insert("P1_HOST_ENV".into(), "a b'c\\".into());
    host.env.insert("not a name".into(), "ignored".into());
    let host = rig.save(host, Server::TargetB).await;
    let lease = rig.connect(host.id).await;
    assert_eq!(
        rig.run(lease.id, "printenv P1_HOST_ENV").await.stdout,
        "a b'c\\\n"
    );
    let agent = rig.run(lease.id, "echo \"${SSH_AUTH_SOCK:-none}\"").await;
    assert_eq!(
        agent.stdout, "none\n",
        "exec channels never ask for the agent"
    );
}
