//! The round 1 scenario of PLAN.md (P9) in a headless gpui window on `FakeCore`: create the
//! vault → see the hosts → open a terminal → split → palette → change a host's mode, "no
//! questions" only after a confirmation → add a rule → answer agent requests with and without
//! grants (a command with `\u{202e}` and a newline shown escaped).

use crate::app_files::AppDirs;
use crate::approvals::{ApprovalBroker, DisplayPiece, display_lines};
use crate::interaction::InteractionBroker;
use crate::launch::init_ui;
use crate::prefs::Prefs;
use crate::services::Services;
use crate::shell::AppShell;
use crate::terminal::PaneState;
use crate::workspace::{ConnectHost, NextAgentMode, OpenSettings, PaneContent, Workspace};
use gpui::{AppContext as _, Entity, Focusable as _, TestAppContext, VisualTestContext};
use gpui_component::{Root, WindowExt as _};
use moorline_api::agent::{
    AgentMode, ApprovalDecision, CallContext, ExecReq, ExecResult, RuleAction, RuleScope,
};
use moorline_api::store::VaultStatus;
use moorline_testkit::fixtures::ids::{WEB_1, WEB_2};
use moorline_testkit::{FAKE_MASTER_PASSWORD, FakeCore, VaultStart};
use std::time::Duration;

/// How long a step may take before the test gives up.
const STEP_TIMEOUT: Duration = Duration::from_secs(10);

/// Lets gpui tasks and the backend runtime run, drawing frames as the real window does, until
/// `done` holds.
fn settle(cx: &mut VisualTestContext, mut done: impl FnMut(&mut VisualTestContext) -> bool) -> bool {
    let started = std::time::Instant::now();
    while started.elapsed() < STEP_TIMEOUT {
        cx.run_until_parked();
        frame(cx);
        if done(cx) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    false
}

/// One frame, after some time has passed: layout, paint, focus and dialog transitions settle
/// like on screen.
fn frame(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(FRAME_TIME);
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
    cx.run_until_parked();
}

/// Simulated time between two frames.
const FRAME_TIME: Duration = Duration::from_millis(50);

fn workspace(shell: &Entity<AppShell>, cx: &mut VisualTestContext) -> Option<Entity<Workspace>> {
    cx.read(|cx| shell.read(cx).workspace().cloned())
}

fn host_mode(workspace: &Entity<Workspace>, host: moorline_api::ids::HostId, cx: &mut VisualTestContext) -> Option<AgentMode> {
    cx.read(|cx| {
        let directory = workspace.read(cx).directory().read(cx);
        directory.host(host).map(|h| h.agent_mode)
    })
}

struct Scenario {
    fake: FakeCore,
    runtime: tokio::runtime::Runtime,
    _dirs: tempfile::TempDir,
}

fn open_app(cx: &mut TestAppContext) -> Option<(Scenario, Entity<AppShell>, &mut VisualTestContext)> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .ok()?;
    let dirs = tempfile::tempdir().ok()?;
    let (approvals, feed_updates) = ApprovalBroker::new();
    let (interaction, questions) = InteractionBroker::new();
    let fake = FakeCore::builder()
        .vault(VaultStart::Uninitialized)
        .approver(approvals.clone())
        .interaction(interaction)
        .build();
    let app_dirs = AppDirs {
        config_dir: dirs.path().join("config"),
        data_dir: dirs.path().join("data"),
    };
    cx.executor().allow_parking();
    let core = fake.core.clone();
    let handle = runtime.handle().clone();
    cx.update(|cx| {
        init_ui(cx);
        cx.set_reduce_motion(true);
        Services::install(core, handle, approvals, app_dirs, cx);
        Prefs::install(cx);
    });
    let mut shell = None;
    let (_, window) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| AppShell::new(feed_updates, questions, window, cx));
        shell = Some(view.clone());
        Root::new(view, window, cx)
    });
    let scenario = Scenario {
        fake,
        runtime,
        _dirs: dirs,
    };
    Some((scenario, shell?, window))
}

#[gpui::test]
fn the_round_one_scenario_runs_on_fake_core(cx: &mut TestAppContext) {
    let Some((scenario, shell, cx)) = open_app(cx) else {
        panic!("the test app did not open");
    };
    let _entered = scenario.runtime.enter();

    // 1. A fresh install creates the vault.
    let unlock = cx.read(|cx| shell.read(cx).unlock_view().cloned());
    let Some(unlock) = unlock else {
        panic!("a new install starts on the create-vault screen");
    };
    assert!(cx.read(|cx| unlock.read(cx).is_creating()));
    cx.update(|window, cx| {
        unlock.update(cx, |view, cx| {
            view.type_password(FAKE_MASTER_PASSWORD, window, cx);
            view.submit(window, cx);
        });
    });
    assert!(settle(cx, |cx| workspace(&shell, cx).is_some()), "the vault opens");
    assert_eq!(scenario.fake.core.vault.status(), VaultStatus::Unlocked);
    let Some(workspace) = workspace(&shell, cx) else {
        return;
    };

    // 2. The hosts appear in the sidebar's directory.
    assert!(
        settle(cx, |cx| cx.read(|cx| workspace.read(cx).directory().read(cx).hosts().len() == 6)),
        "the fixture hosts load"
    );

    // 3. A terminal opens on web-1 (fake shell, demo screen).
    cx.dispatch_action(ConnectHost { host: WEB_1 });
    let live = |cx: &mut VisualTestContext| {
        cx.read(|cx| {
            let workspace = workspace.read(cx);
            let pane = workspace.tabs().active().and_then(|tab| tab.focused()).and_then(PaneContent::terminal);
            pane.is_some_and(|pane| *pane.read(cx).state() == PaneState::Live)
        })
    };
    assert!(settle(cx, live), "the terminal connects");

    // 4. Ctrl/Cmd+D splits the pane: a second terminal to the same host.
    cx.simulate_keystrokes("secondary-d");
    assert!(
        settle(cx, |cx| cx.read(|cx| workspace
            .read(cx)
            .tabs()
            .active()
            .is_some_and(|tab| tab.grid.len() == 2))),
        "the split adds a pane"
    );
    assert!(settle(cx, live), "the new pane connects too");

    // 5. Ctrl/Cmd+K opens the palette, again closes it.
    cx.simulate_keystrokes("secondary-k");
    assert!(cx.read(|cx| workspace.read(cx).palette().is_some()), "the palette opens");
    cx.simulate_keystrokes("secondary-k");
    assert!(cx.read(|cx| workspace.read(cx).palette().is_none()), "the palette closes");

    // 6. Ctrl/Cmd+Shift+A on web-1 (auto edits) asks before "no questions".
    assert_eq!(host_mode(&workspace, WEB_1, cx), Some(AgentMode::AutoEdits));
    let pane_focused = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            let workspace = workspace.read(cx);
            let pane = workspace.tabs().active().and_then(|tab| tab.focused());
            pane.is_some_and(|pane| pane.focus_handle(cx).is_focused(window))
        })
    };
    assert!(settle(cx, pane_focused), "the terminal has the keyboard");
    cx.simulate_keystrokes("secondary-shift-a");
    cx.run_until_parked();
    assert!(cx.update(|window, cx| window.has_active_dialog(cx)), "a confirmation opens");
    assert_eq!(host_mode(&workspace, WEB_1, cx), Some(AgentMode::AutoEdits), "nothing changes before yes");
    cx.dispatch_action(gpui_component::dialog::Confirm { secondary: false });
    assert!(
        settle(cx, |cx| host_mode(&workspace, WEB_1, cx) == Some(AgentMode::Bypass)),
        "confirmed: web-1 runs without questions"
    );
    let audit = scenario.runtime.block_on(scenario.fake.core.audit.tail(1, None));
    let last = audit.ok().and_then(|mut entries| entries.pop()).map(|entry| entry.record);
    assert_eq!(last.as_ref().map(|r| r.tool.as_str()), Some("host_mode"));
    assert_eq!(last.map(|r| r.client), Some("user".to_owned()));

    // 7. Settings → Agents → a new deny rule.
    assert!(
        settle(cx, |cx| !cx.update(|window, cx| window.has_active_dialog(cx))),
        "the confirmation closed"
    );
    let focus_in_workspace = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            let focus = workspace.read(cx).focus_handle(cx);
            focus.contains_focused(window, cx)
        })
    };
    assert!(settle(cx, focus_in_workspace), "focus returns to the workspace after the dialog");
    cx.dispatch_action(OpenSettings);
    let settings = cx.read(|cx| {
        let tab = workspace.read(cx).tabs().active()?;
        match tab.focused()? {
            PaneContent::Settings(settings) => Some(settings.clone()),
            PaneContent::Terminal(_) => None,
        }
    });
    let Some(settings) = settings else {
        panic!("the settings tab opens");
    };
    assert!(settle(cx, |cx| cx.read(|cx| Prefs::agent(cx).is_some())), "agent settings load");
    let rules = cx.read(|cx| settings.read(cx).rules().clone());
    cx.update(|window, cx| {
        rules.update(cx, |editor, cx| {
            editor.set_draft("exec(shutdown *)", RuleAction::Deny, RuleScope::All, window, cx);
            editor.add(window, cx);
        });
    });
    let saved = |cx: &mut VisualTestContext| {
        let stored = scenario.runtime.block_on(scenario.fake.core.hosts.agent_settings());
        stored.is_ok_and(|s| s.rules.iter().any(|r| r.to_string() == "exec(shutdown *)"))
            && cx.read(|cx| rules.read(cx).error().is_none())
    };
    assert!(settle(cx, saved), "the rule is saved in the vault");

    // 8a. A grantable request (web-2 asks for free-form commands), with a bidi override and a
    // newline in the command: shown escaped, answered "for 10 minutes".
    let feed = cx.read(|cx| shell.read(cx).feed().clone());
    let agent = scenario.fake.core.agent.clone();
    let command = "echo safe\u{202e}fdsa\nls /srv".to_owned();
    let call = |host: &str, command: &str| ExecReq {
        host: host.to_owned(),
        command: command.to_owned(),
        cwd: None,
        timeout_secs: 30,
        background_after_secs: 30,
        sudo: false,
        stdin: None,
    };
    let client = CallContext {
        client: "claude-code".to_owned(),
    };
    let grantable = scenario.runtime.spawn({
        let (agent, client, request) = (agent.clone(), client.clone(), call("web-2", &command));
        async move { agent.exec(&client, request).await }
    });
    assert!(settle(cx, |cx| cx.read(|cx| feed.read(cx).pending().len() == 1)), "the request shows");
    let shown = cx.read(|cx| feed.read(cx).pending()[0].clone());
    assert!(shown.grantable, "a plain command on an ask host offers grants");
    assert_eq!(shown.detail, command, "the exact command is in the request");
    let lines = display_lines(&shown.detail);
    assert!(lines[0].contains(&DisplayPiece::Escape("\\u{202e}".into())));
    assert!(lines[0].contains(&DisplayPiece::Escape("\\n".into())));
    assert_eq!(lines.len(), 2, "the newline starts a second line");
    cx.update(|_, cx| {
        feed.update(cx, |feed, cx| {
            feed.answer(shown.id, ApprovalDecision::AllowFor { minutes: 10 }, cx);
        });
    });
    let result = scenario.runtime.block_on(grantable).ok();
    assert!(
        matches!(result, Some(Ok(ExecResult::Done(_)))),
        "the approved command ran: {result:?}"
    );

    // 8b. A request without grants: a dangerous command on web-1, now in "no questions" mode with
    // Dangerous still asking: only "allow" and "deny" are offered; "allow" lets it run once.
    let dangerous = scenario.runtime.spawn({
        let (agent, client) = (agent.clone(), client.clone());
        // `sudo` makes a call Dangerous (the fake agent has no danger patterns; P6 has).
        let request = ExecReq {
            sudo: true,
            ..call("web-1", "systemctl restart nginx")
        };
        async move { agent.exec(&client, request).await }
    });
    if !settle(cx, |cx| cx.read(|cx| feed.read(cx).pending().len() == 1)) {
        let pending = cx.read(|cx| feed.read(cx).pending().len());
        let finished = dangerous.is_finished();
        let outcome = finished.then(|| scenario.runtime.block_on(dangerous));
        panic!("no question for the dangerous call: pending {pending}, outcome {outcome:?}");
    }
    let shown = cx.read(|cx| feed.read(cx).pending()[0].clone());
    assert!(!shown.grantable, "a dangerous command offers no grant");
    assert!(shown.hosts.iter().any(|h| h.id == WEB_1));
    cx.update(|_, cx| {
        feed.update(cx, |feed, cx| {
            feed.answer(shown.id, ApprovalDecision::AllowOnce, cx);
        });
    });
    let result = scenario.runtime.block_on(dangerous).ok();
    assert!(matches!(result, Some(Ok(_))), "allowed once: {result:?}");
    assert!(cx.read(|cx| feed.read(cx).pending().is_empty()), "answered requests leave the feed");

    // The grant from 8a lets the same command through without a question.
    let again = scenario.runtime.block_on(agent.exec(&client, call("web-2", &command)));
    assert!(again.is_ok(), "the 10-minute grant covers the same command");
    assert!(cx.read(|cx| feed.read(cx).pending().is_empty()));
    assert!(host_mode(&workspace, WEB_2, cx).is_some());
}
