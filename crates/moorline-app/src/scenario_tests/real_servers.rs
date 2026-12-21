//! The I2 scenario on the real backends and the testenv servers, through the window as a person
//! uses it: create the vault → add a host → its terminal (host key, password) → a file copied
//! to it over SFTP → a port forward to the testenv nginx → its logs → an agent's command, asked
//! about in the approval feed and allowed there. Run with
//! `MOORLINE_TESTENV_PROJECT=moorline cargo test -p moorline-app -- --ignored`.

use super::real_app::{RealApp, open_real_app, settle_real, type_into};
use super::*;
use crate::workspace::{PaneContent, ToggleContextPanel};
use moorline_api::forward::ForwardState;
use moorline_api::model::Host;
use moorline_api::ssh::ConnectOptions;
use moorline_testkit::env::{
    ACTIVE_UNIT, APP_LOG, NGINX_HOST, NGINX_MARKER, NGINX_PORT, Server, TestEnv, USER,
};
use moorline_ui_panels::LogsPanel;
use moorline_ui_term::TerminalView;
use std::io::{Read as _, Write as _};

/// The master password of the scratch vault.
pub(super) const MASTER: &str = "i2-master-password";

#[gpui::test]
#[ignore = "needs testenv"]
fn add_a_host_then_terminal_sftp_and_a_forward_on_real_servers(cx: &mut TestAppContext) {
    let env = TestEnv::from_env();
    let (app, cx) = open_real_app(cx);
    let _entered = app.runtime.enter();
    create_vault(&app.shell, MASTER, cx);
    let label = format!("i2-target-a-{}", std::process::id());
    let host = add_the_host(&app, &env, &label, cx);
    let terminal = open_its_terminal(&app, &label, cx);
    copy_a_file_to_it(&app, host.id, cx);
    forward_a_port_to_nginx(&app, &terminal, cx);
    read_its_logs(&app, cx);
    the_agent_asks_and_the_feed_answers(&app, &host, cx);
}

/// "New host" in the empty column opens the editor; address, port, user and password are
/// typed, "Save" stores the host (the password as its identity) and closes the editor.
pub(super) fn add_the_host(
    app: &RealApp,
    env: &TestEnv,
    label: &str,
    cx: &mut VisualTestContext,
) -> Host {
    add_the_host_on(app, env, Server::TargetA, label, cx)
}

pub(super) fn add_the_host_on(
    app: &RealApp,
    env: &TestEnv,
    server: Server,
    label: &str,
    cx: &mut VisualTestContext,
) -> Host {
    assert!(
        click(cx, "workspace-new-host"),
        "without hosts the welcome offers one"
    );
    let label_field = "field-hosts.label";
    assert!(
        settle(cx, |cx| cx.debug_bounds(label_field).is_some()),
        "the editor opens"
    );
    type_into(cx, label_field, label);
    type_into(cx, "field-hosts.address", &env.host);
    type_into(cx, "field-hosts.port", &env.port(server).to_string());
    type_into(cx, "field-hosts.username", USER);
    let password = env.password().expect("the testenv password");
    type_into(cx, "field-hosts.password", password.trim());
    assert!(click(cx, "host-save"), "\"save\" is drawn");
    let workspace = app.workspace(cx);
    let saved = |cx: &mut VisualTestContext| {
        cx.read(|cx| {
            let directory = workspace.read(cx).directory().read(cx);
            directory.hosts().iter().find(|h| h.label == label).cloned()
        })
    };
    assert!(
        settle_real(cx, |cx| saved(cx).is_some()),
        "the host is saved"
    );
    let closed = |cx: &mut VisualTestContext| cx.read(|cx| workspace.read(cx).tabs().is_empty());
    assert!(settle(cx, closed), "saving closes the editor");
    saved(cx).expect("the saved host")
}

/// A click on the host opens its terminal: its new key is trusted (the saved password signs
/// in); then a command runs in the shell.
pub(super) fn open_its_terminal(
    app: &RealApp,
    label: &str,
    cx: &mut VisualTestContext,
) -> Entity<TerminalView> {
    let row: &'static str = Box::leak(format!("sidebar-host-{label}").into_boxed_str());
    assert!(click(cx, row), "the host is in the column");
    assert!(
        settle_real(cx, has_dialog),
        "the new host key is asked about"
    );
    assert!(click(cx, "host-key-trust"), "\"trust\" is drawn");
    let workspace = app.workspace(cx);
    let running =
        |cx: &mut VisualTestContext| active_pane_state(&workspace, cx) == Some(ShellState::Running);
    assert!(settle_real(cx, running), "the shell runs");
    let terminal = cx
        .read(|cx| {
            workspace
                .read(cx)
                .focused_content()
                .and_then(PaneContent::terminal)
                .cloned()
        })
        .expect("the tab shows the terminal");
    cx.simulate_input("echo i2-$((6*7))");
    cx.simulate_keystrokes("enter");
    let answered = |cx: &mut VisualTestContext| {
        cx.read(|cx| terminal.read(cx).screen_text().contains("i2-42"))
    };
    assert!(settle_real(cx, answered), "the shell answers on screen");
    terminal
}

/// The SFTP page: this computer on the left, the host on the right; a file found by typing its
/// folder, selected with a click and copied with F5 lands in the host's home folder.
fn copy_a_file_to_it(app: &RealApp, host: moorline_api::ids::HostId, cx: &mut VisualTestContext) {
    let local = app.dirs.path().join("upload");
    std::fs::create_dir_all(&local).expect("a local folder");
    let name = format!("i2-e2e-{}.txt", std::process::id());
    let contents = format!("moorline i2 {}\n", std::process::id());
    std::fs::write(local.join(&name), &contents).expect("a local file");

    assert!(click(cx, "section-sftp"), "the SFTP page is in the column");
    assert!(
        settle(cx, |cx| cx.debug_bounds("left-path").is_some()),
        "the SFTP page opens"
    );
    type_into(cx, "left-path", &local.to_string_lossy());
    cx.simulate_keystrokes("enter");
    let row: &'static str = Box::leak(format!("left-row-{name}").into_boxed_str());
    assert!(
        settle_real(cx, |cx| cx.debug_bounds(row).is_some()),
        "the local file is listed"
    );
    let remote_ready = |cx: &mut VisualTestContext| cx.debug_bounds("right-list").is_some();
    assert!(
        settle_real(cx, remote_ready),
        "the host side lists its home"
    );
    assert!(click(cx, row));
    cx.simulate_keystrokes("f5");
    let landed: &'static str = Box::leak(format!("right-row-{name}").into_boxed_str());
    let shown = settle_real(cx, |cx| cx.debug_bounds(landed).is_some());
    assert!(shown, "the copy shows on the host");

    let core = app.core.clone();
    let remote = app.runtime.block_on(async move {
        let options = ConnectOptions {
            reuse: true,
            ..ConnectOptions::default()
        };
        let lease = core.sessions.connect(host, options).await?;
        let fs = core.fs.fs(lease.id).await?;
        let path = format!("{}/{name}", fs.home_dir().await?);
        let bytes = fs.read_range(&path, 0, 4096).await?;
        fs.remove(&path, false).await?;
        Ok::<_, moorline_api::KError>(bytes)
    });
    let remote = remote.expect("the copy reads back over SFTP");
    assert_eq!(
        String::from_utf8_lossy(&remote),
        contents,
        "the same bytes arrived"
    );
}

/// Back on the terminal, the right panel's "Ports" opens the host's forwards; a `-L` to the
/// testenv nginx is typed and started, and a request through it gets nginx's page.
fn forward_a_port_to_nginx(
    app: &RealApp,
    terminal: &Entity<TerminalView>,
    cx: &mut VisualTestContext,
) {
    cx.simulate_keystrokes("secondary-1");
    let workspace = app.workspace(cx);
    let on_terminal = |cx: &mut VisualTestContext| {
        cx.read(|cx| {
            workspace
                .read(cx)
                .focused_content()
                .and_then(PaneContent::terminal)
                == Some(terminal)
        })
    };
    assert!(
        settle(cx, on_terminal),
        "Ctrl/Cmd+1 brings the terminal back"
    );
    cx.simulate_keystrokes(keys_of::<ToggleContextPanel>());
    assert!(
        click(cx, "panel-ports"),
        "the right panel shows its switcher"
    );
    assert!(
        click(cx, "forwards-new"),
        "the host's forwards offer a new one"
    );
    let port = free_port();
    type_into(cx, "field-forwards.bind_port", &port.to_string());
    type_into(cx, "field-forwards.target_host", NGINX_HOST);
    type_into(cx, "field-forwards.target_port", &NGINX_PORT.to_string());
    assert!(click(cx, "forward-submit"), "\"start\" is drawn");
    let forwards = app.core.forwards.clone();
    let running = |_: &mut VisualTestContext| {
        forwards.list().iter().any(
            |f| matches!(f.state, ForwardState::Listening { bound_port } if bound_port == port),
        )
    };
    assert!(settle_real(cx, running), "the forward runs");
    let page = std::thread::spawn(move || http_get(port))
        .join()
        .expect("the request ends");
    assert!(
        page.contains(NGINX_MARKER),
        "nginx answers through the forward: {page}"
    );
    let started = app.core.forwards.list();
    for forward in started {
        let forwards = app.core.forwards.clone();
        let _closed = app
            .runtime
            .block_on(async move { forwards.close(forward.id).await });
    }
}

/// A port nobody listens on right now.
fn free_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a free port");
    listener.local_addr().expect("its address").port()
}

/// `GET /` through `127.0.0.1:port`.
fn http_get(port: u16) -> String {
    let mut stream =
        std::net::TcpStream::connect(("127.0.0.1", port)).expect("the forward listens");
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .expect("a read timeout");
    let request = format!("GET / HTTP/1.0\r\nHost: {NGINX_HOST}\r\n\r\n");
    stream
        .write_all(request.as_bytes())
        .expect("the request is sent");
    let mut page = String::new();
    let _read = stream.read_to_string(&mut page);
    page
}

/// The right panel's "Logs": the system journal first, then a unit's journal and a log file
/// typed into its field.
fn read_its_logs(app: &RealApp, cx: &mut VisualTestContext) {
    assert!(click(cx, "panel-logs"), "the switcher shows \"logs\"");
    let workspace = app.workspace(cx);
    let logs = |cx: &mut VisualTestContext| {
        cx.read(|cx| {
            let built = workspace.read(cx).context_panel().built.as_ref()?;
            built.view.clone().downcast::<LogsPanel>().ok()
        })
    };
    assert!(
        settle(cx, |cx| logs(cx).is_some()),
        "the logs panel is built"
    );
    let panel = logs(cx).expect("the logs panel");
    let shown = |cx: &mut VisualTestContext| cx.read(|cx| panel.read(cx).text().map(str::to_owned));
    assert!(
        settle_real(cx, |cx| shown(cx).is_some()),
        "the journal is read"
    );
    for source in [ACTIVE_UNIT, APP_LOG] {
        let before = shown(cx);
        type_into(cx, "logs-source", source);
        cx.simulate_keystrokes("enter");
        let changed = |cx: &mut VisualTestContext| {
            let now = shown(cx);
            now.as_deref().is_some_and(|text| !text.is_empty()) && now != before
        };
        assert!(settle_real(cx, changed), "{source} is shown");
    }
}

/// The host in "Ask": an agent's command (not read-only) waits in the feed; "Allow" runs it on
/// the server through the real agent service and SSH.
fn the_agent_asks_and_the_feed_answers(app: &RealApp, host: &Host, cx: &mut VisualTestContext) {
    let mut asking = host.clone();
    asking.agent_mode = AgentMode::Ask;
    let store = app.core.hosts.clone();
    app.runtime
        .block_on(async move { store.upsert_host(asking).await })
        .expect("the host asks agents now");
    let agent = app.core.agent.clone();
    let request = ExecReq {
        host: host.label.clone(),
        ..exec("", "printf 'i2-%s' agent")
    };
    let call = app
        .runtime
        .spawn(async move { agent.exec(&claude(), request).await });
    let feed = cx.read(|cx| app.shell.read(cx).feed().clone());
    assert!(
        settle_real(cx, |cx| pending(&feed, cx) == 1),
        "the request shows"
    );
    assert!(
        click_after_reading(cx, "approval-allow-0"),
        "\"allow\" is drawn"
    );
    let result = app.runtime.block_on(call).expect("the call ends");
    let Ok(ExecResult::Done(output)) = result else {
        panic!("the allowed command ran: {result:?}");
    };
    assert_eq!(output.stdout.trim(), "i2-agent");
    assert_eq!(pending(&feed, cx), 0, "answered requests leave the feed");
}
