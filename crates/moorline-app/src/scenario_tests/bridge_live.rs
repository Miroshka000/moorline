//! I3, manual: a live Claude Code (`claude -p` with `--mcp-config`, no
//! change to its config) drives the real window's agent through the real `moorline-mcp` binary.
//! The test plays the user: it allows every question in the feed except `i3-timeout`, which it
//! leaves to time out, and trusts the second host's key in the dialog.

use super::bridge_chain::mcp_bin;
use super::real_app::{open_real_app, settle_real};
use super::real_servers::{MASTER, add_the_host, open_its_terminal};
use super::*;
use moorline_api::ids::HostId;
use moorline_mcp::AgentToken;
use moorline_mcp::ipc::{IpcEndpoint, IpcServer, IpcServerConfig};
use moorline_testkit::env::{DOCKER_IMAGE, Server, TestEnv};
use std::process::Stdio;
use tokio::process::Command;

const APPROVAL_TIMEOUT_SECS: u32 = 5;
const LIVE_LIMIT: Duration = Duration::from_secs(900);

#[gpui::test]
#[ignore = "needs testenv and a live claude"]
fn live_claude_code_through_the_bridge(cx: &mut TestAppContext) {
    // Manual: it needs a logged-in Claude Code, which `cargo test -- --ignored` cannot provide.
    if std::env::var_os("CLAUDE_BIN").is_none() {
        eprintln!("skipped: set CLAUDE_BIN to a logged-in `claude` to run this scenario");
        return;
    }
    let env = TestEnv::from_env();
    let run = format!("{:x}", std::process::id());
    let (app, cx) = open_real_app(cx);
    let _entered = app.runtime.enter();
    create_vault(&app.shell, MASTER, cx);
    let label_a = format!("i3-live-a-{run}");
    let label_b = format!("i3-live-b-{run}");
    let host_a = add_the_host(&app, &env, &label_a, cx);
    open_its_terminal(&app, &label_a, cx);

    let store = app.core.hosts.clone();
    let mut a = host_a.clone();
    a.agent_mode = AgentMode::Ask;
    let mut b = env.host(Server::TargetB, moorline_testkit::env::USER);
    b.id = HostId::new();
    b.label = label_b.clone();
    b.identity = host_a.identity;
    b.agent_mode = AgentMode::Ask;
    app.runtime.block_on(async move {
        store.upsert_host(a).await.expect("A in Ask");
        store.upsert_host(b).await.expect("B in Ask");
        let mut settings = store.agent_settings().await.expect("settings");
        settings.approval_timeout_secs = APPROVAL_TIMEOUT_SECS;
        store.set_agent_settings(settings).await.expect("timeout");
    });
    let image = format!("i3-live:{run}");
    let tag = env.clone();
    let tagged_image = image.clone();
    app.runtime
        .block_on(async move {
            tag.compose_exec(
                Server::TargetA,
                &[
                    "docker",
                    "-H",
                    "tcp://dind-a:2375",
                    "tag",
                    DOCKER_IMAGE,
                    &tagged_image,
                ],
            )
            .await
        })
        .expect("image tagged on target-a");

    let sandbox = tempfile::tempdir().expect("sandbox");
    let local = sandbox.path().join(format!("i3-live-{run}.txt"));
    std::fs::write(&local, format!("i3 live {run}\n")).expect("local file");
    let endpoint = IpcEndpoint::at(format!(r"\\.\pipe\i3-live-{run}"));
    let agent = app.core.agent.clone();
    let (config_dir, served_endpoint) = (sandbox.path().join("cfg"), endpoint.clone());
    std::fs::create_dir_all(&config_dir).expect("cfg");
    let bind_dir = config_dir.clone();
    let control = app.runtime.block_on(async move {
        let server = IpcServer::bind(IpcServerConfig {
            endpoint: served_endpoint,
            token: AgentToken::load_or_create(&bind_dir).await.expect("token"),
            app_version: "i3-live".to_owned(),
            headless: false,
        })
        .await
        .expect("bind");
        let control = server.control();
        tokio::spawn(server.serve(agent));
        control
    });
    let bin = mcp_bin().display().to_string();
    let mcp_config = serde_json::json!({"mcpServers": {"moorline": {
        "command": bin,
        "args": ["--config-dir", config_dir, "--endpoint", endpoint.as_os_str().to_string_lossy(), "--no-launch"]
    }}});
    let mcp_config_path = sandbox.path().join("mcp.json");
    std::fs::write(&mcp_config_path, mcp_config.to_string()).expect("mcp config");
    let remote = format!("/tmp/i3-live-{run}.txt");
    let prompt = format!(
        "Use only the moorline MCP tools, one step at a time, no other commands. \
         1) hosts_list. 2) host_status of host '{label_a}'. 3) logs of '{label_a}': journal of unit \
         nginx.service, last 3 lines. 4) exec on '{label_a}' the command `printf i3-timeout`; the \
         user will not answer it: report the error kind you get and do not retry it. 5) transfer the \
         local file '{}' to '{label_a}' at '{remote}' and poll transfer_status until it is done. \
         6) docker_image_transfer of image '{image}' from '{label_a}' to '{label_b}' and poll \
         job_status until it ends. Finish with one line per step: step number, tool, ok or the \
         error kind.",
        local.display()
    );
    let claude = app.runtime.spawn({
        let cwd = sandbox.path().to_owned();
        async move {
            Command::new(std::env::var("CLAUDE_BIN").expect("CLAUDE_BIN"))
                .arg("-p")
                .arg(prompt)
                .arg("--mcp-config")
                .arg(mcp_config_path)
                .arg("--strict-mcp-config")
                .arg("--allowedTools")
                .arg("mcp__moorline")
                .arg("--max-turns")
                .arg("40")
                .current_dir(cwd)
                .stdin(Stdio::null())
                .kill_on_drop(true)
                .output()
                .await
        }
    });

    let feed = cx.read(|cx| app.shell.read(cx).feed().clone());
    let started = std::time::Instant::now();
    let mut timed_out_left = 0;
    while !claude.is_finished() && started.elapsed() < LIVE_LIMIT {
        settle(cx, |cx| pending(&feed, cx) > 0 || has_dialog(cx));
        if has_dialog(cx) && cx.debug_bounds("host-key-trust").is_some() {
            eprintln!("live: trusting a host key in the dialog");
            click(cx, "host-key-trust");
            continue;
        }
        let shown = cx.read(|cx| feed.read(cx).pending());
        let Some(first) = shown.first() else { continue };
        if first.detail.contains("i3-timeout") {
            timed_out_left += 1;
            assert_eq!(first.client, "claude-code");
            eprintln!(
                "live: leaving to time out: {} | {}",
                first.summary, first.detail
            );
            assert!(
                settle_real(cx, |cx| pending(&feed, cx) == 0),
                "the timeout withdraws the card"
            );
            continue;
        }
        eprintln!(
            "live: allowing {} | {} | {}",
            first.client, first.summary, first.detail
        );
        click_after_reading(cx, "approval-allow-0");
    }
    let output = app
        .runtime
        .block_on(claude)
        .expect("claude task")
        .expect("claude ran");
    eprintln!("claude status: {:?}", output.status);
    eprintln!(
        "claude stdout:\n{}",
        String::from_utf8_lossy(&output.stdout)
    );
    eprintln!(
        "claude stderr:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let audit = app.core.audit.clone();
    let records = app
        .runtime
        .block_on(async move { audit.tail(200, None).await.expect("audit") });
    for entry in records.iter().rev() {
        let r = &entry.record;
        eprintln!(
            "audit: {} {} {:?} {}",
            r.client, r.tool, r.outcome, r.args_summary
        );
    }
    control.shutdown();
    let clean = env.clone();
    let (rm_image, rm_file) = (image.clone(), remote.clone());
    app.runtime.block_on(async move {
        let _ = clean
            .compose_exec(
                Server::TargetA,
                &["docker", "-H", "tcp://dind-a:2375", "rmi", &rm_image],
            )
            .await;
        let _ = clean
            .compose_exec(
                Server::TargetB,
                &["docker", "-H", "tcp://dind-b:2375", "rmi", &rm_image],
            )
            .await;
        let _ = clean
            .compose_exec(Server::TargetA, &["rm", "-f", &rm_file])
            .await;
    });
    assert!(
        timed_out_left >= 1,
        "Claude Code's exec was left to time out"
    );
    assert!(output.status.success());
}
