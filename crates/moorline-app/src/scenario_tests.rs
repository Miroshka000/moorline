//! The round 1 scenario of PLAN.md (P9) in a headless gpui window on `FakeCore`: create the
//! vault → see the hosts → open a terminal → split → palette → change a host's mode, "no
//! questions" only after a confirmation → add a rule → answer agent requests with and without
//! grants (a command with `\u{202e}` and a newline shown escaped). Buttons are clicked where
//! they are drawn; plus the host-key dialog and the OS notification of a request.

use crate::app_files::AppDirs;
use crate::approvals::{ARMING_DELAY, ApprovalBroker, DisplayPiece, display_lines};
use crate::interaction::InteractionBroker;
use crate::launch::init_ui;
use crate::prefs::Prefs;
use crate::services::Services;
use crate::shell::AppShell;
use crate::terminal::PaneState;
use crate::workspace::{ConnectHost, OpenSettings, PaneContent, Workspace};
use gpui::{AppContext as _, Entity, Focusable as _, Modifiers, TestAppContext, VisualTestContext};
use gpui_component::{Root, WindowExt as _};
use moorline_api::agent::{AgentMode, CallContext, ExecReq, ExecResult, RuleAction, RuleScope};
use moorline_api::ids::HostId;
use moorline_api::store::VaultStatus;
use moorline_testkit::fixtures::ids::{STAGING, WEB_1, WEB_2};
use moorline_testkit::{FAKE_MASTER_PASSWORD, FakeCore, VaultStart};
use std::time::Duration;

/// How long a step may take before the test gives up.
const STEP_TIMEOUT: Duration = Duration::from_secs(10);
/// Simulated time between two frames.
const FRAME_TIME: Duration = Duration::from_millis(50);

/// Lets gpui tasks and the backend runtime run, drawing frames as the real window does, until
/// `done` holds.
fn settle(
    cx: &mut VisualTestContext,
    mut done: impl FnMut(&mut VisualTestContext) -> bool,
) -> bool {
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

/// Clicks the element drawn with `selector` (see `debug_selector`) after a person's reading
/// time (longer than the approval feed's arming delay); `false` if it is not drawn.
fn click(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    let frames = ARMING_DELAY.as_millis() / FRAME_TIME.as_millis() + 1;
    for _ in 0..frames {
        frame(cx);
    }
    click_now(cx, selector)
}

/// Clicks right away, as a double click would.
fn click_now(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    frame(cx);
    let Some(bounds) = cx.debug_bounds(selector) else {
        return false;
    };
    cx.simulate_click(bounds.center(), Modifiers::none());
    frame(cx);
    true
}

fn workspace(shell: &Entity<AppShell>, cx: &mut VisualTestContext) -> Option<Entity<Workspace>> {
    cx.read(|cx| shell.read(cx).workspace().cloned())
}

fn host_mode(
    workspace: &Entity<Workspace>,
    host: HostId,
    cx: &mut VisualTestContext,
) -> Option<AgentMode> {
    cx.read(|cx| {
        let directory = workspace.read(cx).directory().read(cx);
        directory.host(host).map(|h| h.agent_mode)
    })
}

fn active_pane_state(
    workspace: &Entity<Workspace>,
    cx: &mut VisualTestContext,
) -> Option<PaneState> {
    cx.read(|cx| {
        let workspace = workspace.read(cx);
        let tab = workspace.tabs().active()?;
        let pane = tab.focused()?.terminal()?;
        Some(pane.read(cx).state().clone())
    })
}

fn exec(host: &str, command: &str) -> ExecReq {
    ExecReq {
        host: host.to_owned(),
        command: command.to_owned(),
        cwd: None,
        timeout_secs: 30,
        background_after_secs: 30,
        sudo: false,
        stdin: None,
    }
}

fn claude() -> CallContext {
    CallContext {
        client: "claude-code".to_owned(),
    }
}

struct Scenario {
    fake: FakeCore,
    runtime: tokio::runtime::Runtime,
    _dirs: tempfile::TempDir,
}

/// The app's window on a fake core whose vault starts as `start`.
fn open_app(
    cx: &mut TestAppContext,
    start: VaultStart,
) -> Option<(Scenario, Entity<AppShell>, &mut VisualTestContext)> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .ok()?;
    let dirs = tempfile::tempdir().ok()?;
    let (approvals, feed_updates) = ApprovalBroker::new();
    let (interaction, questions) = InteractionBroker::new();
    let fake = FakeCore::builder()
        .vault(start)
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
    let Some((scenario, shell, cx)) = open_app(cx, VaultStart::Uninitialized) else {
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
            view.type_password(FAKE_MASTER_PASSWORD, window, cx)
        });
    });
    assert!(click(cx, "unlock-submit"), "the create button is drawn");
    assert!(
        settle(cx, |cx| workspace(&shell, cx).is_some()),
        "the vault opens"
    );
    assert_eq!(scenario.fake.core.vault.status(), VaultStatus::Unlocked);
    let Some(workspace) = workspace(&shell, cx) else {
        return;
    };

    // 2. The hosts appear in the sidebar's directory.
    assert!(
        settle(cx, |cx| cx.read(|cx| workspace
            .read(cx)
            .directory()
            .read(cx)
            .hosts()
            .len()
            == 6)),
        "the fixture hosts load"
    );

    // 3. A terminal opens on web-1 (fake shell, demo screen).
    cx.dispatch_action(ConnectHost { host: WEB_1 });
    let live =
        |cx: &mut VisualTestContext| active_pane_state(&workspace, cx) == Some(PaneState::Live);
    assert!(settle(cx, live), "the terminal connects");

    // 4. Ctrl/Cmd+D splits the pane: a second terminal to the same host.
    cx.simulate_keystrokes("secondary-d");
    let split = |cx: &mut VisualTestContext| {
        cx.read(|cx| {
            workspace
                .read(cx)
                .tabs()
                .active()
                .is_some_and(|tab| tab.grid.len() == 2)
        })
    };
    assert!(settle(cx, split), "the split adds a pane");
    assert!(settle(cx, live), "the new pane connects too");

    // 5. Ctrl/Cmd+K opens the palette, again closes it.
    cx.simulate_keystrokes("secondary-k");
    assert!(
        cx.read(|cx| workspace.read(cx).palette().is_some()),
        "the palette opens"
    );
    cx.simulate_keystrokes("secondary-k");
    assert!(
        cx.read(|cx| workspace.read(cx).palette().is_none()),
        "the palette closes"
    );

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
    assert!(
        cx.update(|window, cx| window.has_active_dialog(cx)),
        "a confirmation opens"
    );
    assert_eq!(
        host_mode(&workspace, WEB_1, cx),
        Some(AgentMode::AutoEdits),
        "nothing changes before yes"
    );
    cx.dispatch_action(gpui_component::dialog::Confirm { secondary: false });
    assert!(
        settle(cx, |cx| host_mode(&workspace, WEB_1, cx)
            == Some(AgentMode::Bypass)),
        "confirmed: web-1 runs without questions"
    );
    let audit = scenario
        .runtime
        .block_on(scenario.fake.core.audit.tail(1, None));
    let last = audit
        .ok()
        .and_then(|mut entries| entries.pop())
        .map(|entry| entry.record);
    assert_eq!(last.as_ref().map(|r| r.tool.as_str()), Some("host_mode"));
    assert_eq!(last.map(|r| r.client), Some("user".to_owned()));
    let focus_in_workspace = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            workspace
                .read(cx)
                .focus_handle(cx)
                .contains_focused(window, cx)
        })
    };
    assert!(
        settle(cx, focus_in_workspace),
        "the keyboard returns to the workspace"
    );

    // 7. Settings → Agents → a new deny rule.
    cx.dispatch_action(OpenSettings);
    let settings = cx.read(|cx| match workspace.read(cx).tabs().active()?.focused()? {
        PaneContent::Settings(settings) => Some(settings.clone()),
        PaneContent::Terminal(_) => None,
    });
    let Some(settings) = settings else {
        panic!("the settings tab opens");
    };
    assert!(
        settle(cx, |cx| cx.read(|cx| Prefs::agent(cx).is_some())),
        "agent settings load"
    );
    let rules = cx.read(|cx| settings.read(cx).rules().clone());
    cx.update(|window, cx| {
        rules.update(cx, |editor, cx| {
            editor.set_draft(
                "exec(shutdown *)",
                RuleAction::Deny,
                RuleScope::All,
                window,
                cx,
            );
            editor.add(window, cx);
        });
    });
    let saved = |cx: &mut VisualTestContext| {
        let stored = scenario
            .runtime
            .block_on(scenario.fake.core.hosts.agent_settings());
        stored.is_ok_and(|s| s.rules.iter().any(|r| r.to_string() == "exec(shutdown *)"))
            && cx.read(|cx| rules.read(cx).error().is_none())
    };
    assert!(settle(cx, saved), "the rule is saved in the vault");

    // 8a. A grantable request (web-2 asks for free-form commands), with a bidi override and a
    // newline in the command: shown escaped, answered "for 10 minutes" with its button.
    let feed = cx.read(|cx| shell.read(cx).feed().clone());
    let agent = scenario.fake.core.agent.clone();
    let command = "echo safe\u{202e}fdsa\nls /srv";
    let grantable = scenario.runtime.spawn({
        let (agent, request) = (agent.clone(), exec("web-2", command));
        async move { agent.exec(&claude(), request).await }
    });
    let one_waiting = |cx: &mut VisualTestContext| cx.read(|cx| feed.read(cx).pending().len() == 1);
    assert!(settle(cx, one_waiting), "the request shows");
    let shown = cx.read(|cx| feed.read(cx).pending()[0].clone());
    assert!(
        shown.grantable,
        "a plain command on an ask host offers grants"
    );
    assert_eq!(shown.detail, command, "the exact command is in the request");
    let lines = display_lines(&shown.detail);
    assert!(lines[0].contains(&DisplayPiece::Escape("\\u{202e}".into())));
    assert!(lines[0].contains(&DisplayPiece::Escape("\\n".into())));
    assert_eq!(lines.len(), 2, "the newline starts a second line");
    assert!(
        cx.debug_bounds("approval-always").is_some(),
        "\"always\" is offered"
    );
    assert!(
        click(cx, "approval-allow-for"),
        "\"for 10 minutes\" is drawn"
    );
    let result = scenario.runtime.block_on(grantable).ok();
    assert!(
        matches!(result, Some(Ok(ExecResult::Done(_)))),
        "the approved command ran: {result:?}"
    );

    // 8b. A request without grants: a dangerous command on web-1, now in "no questions" mode with
    // Dangerous still asking: only "allow" and "deny" are drawn; "allow" lets it run once.
    let dangerous = scenario.runtime.spawn({
        let agent = agent.clone();
        // `sudo` makes a call Dangerous (the fake agent has no danger patterns; P6 has).
        let request = ExecReq {
            sudo: true,
            ..exec("web-1", "systemctl restart nginx")
        };
        async move { agent.exec(&claude(), request).await }
    });
    assert!(settle(cx, one_waiting), "the dangerous request shows");
    let shown = cx.read(|cx| feed.read(cx).pending()[0].clone());
    assert!(!shown.grantable, "a dangerous command offers no grant");
    assert!(shown.hosts.iter().any(|h| h.id == WEB_1));
    frame(cx);
    assert!(
        cx.debug_bounds("approval-allow-for").is_none(),
        "no grant buttons"
    );
    assert!(cx.debug_bounds("approval-always").is_none());
    assert!(click(cx, "approval-allow"), "\"allow\" is drawn");
    let result = scenario.runtime.block_on(dangerous).ok();
    assert!(matches!(result, Some(Ok(_))), "allowed once: {result:?}");
    assert!(
        cx.read(|cx| feed.read(cx).pending().is_empty()),
        "answered requests leave the feed"
    );

    // The grant from 8a lets the same command through without a question.
    let again = scenario
        .runtime
        .block_on(agent.exec(&claude(), exec("web-2", command)));
    assert!(again.is_ok(), "the 10-minute grant covers the same command");
    assert!(cx.read(|cx| feed.read(cx).pending().is_empty()));
    assert!(host_mode(&workspace, WEB_2, cx).is_some());
}

#[gpui::test]
fn a_new_host_key_is_asked_and_trust_once_connects(cx: &mut TestAppContext) {
    let Some((scenario, shell, cx)) = open_app(cx, VaultStart::Unlocked) else {
        panic!("the test app did not open");
    };
    let _entered = scenario.runtime.enter();
    let Some(workspace) = workspace(&shell, cx) else {
        panic!("an open vault starts on the workspace");
    };
    // staging is the fixture host without a known key.
    cx.dispatch_action(ConnectHost { host: STAGING });
    let asking = |cx: &mut VisualTestContext| cx.update(|window, cx| window.has_active_dialog(cx));
    assert!(settle(cx, asking), "the host key question opens");
    assert_eq!(active_pane_state(&workspace, cx), Some(PaneState::Opening));
    assert!(click(cx, "host-key-once"), "\"only this time\" is drawn");
    let live =
        |cx: &mut VisualTestContext| active_pane_state(&workspace, cx) == Some(PaneState::Live);
    assert!(settle(cx, live), "trusted once: the shell opens");
    assert!(!cx.update(|window, cx| window.has_active_dialog(cx)));
}

#[gpui::test]
fn a_rejected_host_key_fails_the_connection(cx: &mut TestAppContext) {
    let Some((scenario, shell, cx)) = open_app(cx, VaultStart::Unlocked) else {
        panic!("the test app did not open");
    };
    let _entered = scenario.runtime.enter();
    let Some(workspace) = workspace(&shell, cx) else {
        panic!("an open vault starts on the workspace");
    };
    cx.dispatch_action(ConnectHost { host: STAGING });
    let asking = |cx: &mut VisualTestContext| cx.update(|window, cx| window.has_active_dialog(cx));
    assert!(settle(cx, asking), "the host key question opens");
    assert!(click(cx, "host-key-reject"), "\"reject\" is drawn");
    let failed = |cx: &mut VisualTestContext| {
        matches!(
            active_pane_state(&workspace, cx),
            Some(PaneState::Failed(_))
        )
    };
    assert!(settle(cx, failed), "a rejected key stops the connection");
}

#[gpui::test]
fn a_request_while_the_window_is_in_the_background_notifies_the_os(cx: &mut TestAppContext) {
    let Some((scenario, shell, cx)) = open_app(cx, VaultStart::Unlocked) else {
        panic!("the test app did not open");
    };
    let _entered = scenario.runtime.enter();
    let feed = cx.read(|cx| shell.read(cx).feed().clone());
    cx.deactivate_window();
    let waiting = scenario.runtime.spawn({
        let agent = scenario.fake.core.agent.clone();
        async move { agent.exec(&claude(), exec("web-2", "date")).await }
    });
    assert!(settle(cx, |cx| cx.read(|cx| !feed.read(cx).pending().is_empty())));
    let shown = cx.shown_system_notifications();
    assert_eq!(shown.len(), 1, "one OS notification per request");
    assert!(shown[0].title.contains("claude-code"), "{}", shown[0].title);
    assert!(
        shown[0].actions.is_empty(),
        "answers are given in the window only"
    );
    assert!(click(cx, "approval-deny"));
    let refused = scenario.runtime.block_on(waiting).ok();
    assert!(
        matches!(refused, Some(Err(moorline_api::KError::UserDenied))),
        "denied: {refused:?}"
    );
}

#[gpui::test]
fn an_unanswered_request_leaves_the_feed_when_it_times_out(cx: &mut TestAppContext) {
    let Some((scenario, shell, cx)) = open_app(cx, VaultStart::Unlocked) else {
        panic!("the test app did not open");
    };
    let _entered = scenario.runtime.enter();
    let hosts = scenario.fake.core.hosts.clone();
    let shortened = scenario.runtime.block_on(async move {
        let mut settings = hosts.agent_settings().await?;
        settings.approval_timeout_secs = 1;
        hosts.set_agent_settings(settings).await
    });
    assert!(shortened.is_ok());
    let feed = cx.read(|cx| shell.read(cx).feed().clone());
    let waiting = scenario.runtime.spawn({
        let agent = scenario.fake.core.agent.clone();
        async move { agent.exec(&claude(), exec("web-2", "date")).await }
    });
    assert!(settle(cx, |cx| cx.read(|cx| feed.read(cx).pending().len() == 1)));
    assert!(
        settle(cx, |cx| cx.read(|cx| feed.read(cx).pending().is_empty())),
        "the timed-out request is withdrawn from the feed"
    );
    let result = scenario.runtime.block_on(waiting).ok();
    assert!(
        matches!(
            result,
            Some(Err(moorline_api::KError::ApprovalTimeout { .. }))
        ),
        "{result:?}"
    );
}

#[gpui::test]
fn locking_shows_the_unlock_screen_and_unlocking_brings_the_tabs_back(cx: &mut TestAppContext) {
    let Some((scenario, shell, cx)) = open_app(cx, VaultStart::Unlocked) else {
        panic!("the test app did not open");
    };
    let _entered = scenario.runtime.enter();
    let Some(workspace) = workspace(&shell, cx) else {
        panic!("an open vault starts on the workspace");
    };
    cx.dispatch_action(ConnectHost { host: WEB_1 });
    let live =
        |cx: &mut VisualTestContext| active_pane_state(&workspace, cx) == Some(PaneState::Live);
    assert!(settle(cx, live));
    cx.simulate_keystrokes("secondary-shift-l");
    let locked = |cx: &mut VisualTestContext| cx.read(|cx| shell.read(cx).unlock_view().is_some());
    assert!(
        settle(cx, locked),
        "the unlock screen replaces the workspace"
    );
    assert_eq!(scenario.fake.core.vault.status(), VaultStatus::Locked);
    assert!(
        cx.read(|cx| Prefs::agent(cx).is_none()),
        "agent permissions are forgotten"
    );
    let Some(unlock) = cx.read(|cx| shell.read(cx).unlock_view().cloned()) else {
        return;
    };
    assert!(!cx.read(|cx| unlock.read(cx).is_creating()));
    cx.update(|window, cx| {
        unlock.update(cx, |view, cx| {
            view.type_password("not the password", window, cx)
        });
    });
    assert!(click(cx, "unlock-submit"));
    let refused = |cx: &mut VisualTestContext| cx.read(|cx| unlock.read(cx).error().is_some());
    assert!(settle(cx, refused), "a wrong password is refused");
    assert_eq!(scenario.fake.core.vault.status(), VaultStatus::Locked);
    cx.update(|window, cx| {
        unlock.update(cx, |view, cx| {
            view.type_password(FAKE_MASTER_PASSWORD, window, cx)
        });
    });
    assert!(click(cx, "unlock-submit"));
    let unlocked =
        |cx: &mut VisualTestContext| cx.read(|cx| shell.read(cx).unlock_view().is_none());
    assert!(settle(cx, unlocked));
    assert_eq!(
        cx.read(|cx| workspace.read(cx).tabs().len()),
        1,
        "the open tab survived the lock"
    );
    assert!(settle(cx, live), "and its session too");
}

#[gpui::test]
fn appearance_and_language_follow_the_settings(cx: &mut TestAppContext) {
    let Some((scenario, _shell, cx)) = open_app(cx, VaultStart::Unlocked) else {
        panic!("the test app did not open");
    };
    let _entered = scenario.runtime.enter();
    cx.update(|_, cx| {
        Prefs::update_settings(cx, |s| {
            s.theme = moorline_api::settings::ThemeMode::Dark;
            s.accent = Some("#16a34a".to_owned());
            s.density = moorline_api::settings::Density::Compact;
            s.language = Some("ru".to_owned());
        });
    });
    frame(cx);
    let (dark, primary, font_size) = cx.read(|cx| {
        let theme = gpui_component::Theme::global(cx);
        (theme.is_dark(), theme.primary, theme.font_size)
    });
    assert!(dark);
    assert_eq!(Some(primary), crate::theme::parse_accent("#16a34a"));
    assert_eq!(
        font_size,
        crate::theme::density_font_size(moorline_api::settings::Density::Compact)
    );
    assert_eq!(&*rust_i18n::locale(), "ru");
    let stored = scenario.fake.core.settings.get();
    assert!(
        settle(cx, |_| scenario
            .fake
            .core
            .settings
            .get()
            .language
            .as_deref()
            == Some("ru")),
        "saved to settings.toml: {stored:?}"
    );
    cx.update(|_, cx| Prefs::update_settings(cx, |s| s.language = Some("en".to_owned())));
    assert_eq!(&*rust_i18n::locale(), "en");
}

#[gpui::test]
fn a_double_click_does_not_approve_the_request_that_slides_up(cx: &mut TestAppContext) {
    let Some((scenario, shell, cx)) = open_app(cx, VaultStart::Unlocked) else {
        panic!("the test app did not open");
    };
    let _entered = scenario.runtime.enter();
    let feed = cx.read(|cx| shell.read(cx).feed().clone());
    let calls: Vec<_> = ["date", "uptime -p"]
        .into_iter()
        .map(|command| {
            let agent = scenario.fake.core.agent.clone();
            scenario
                .runtime
                .spawn(async move { agent.exec(&claude(), exec("web-2", command)).await })
        })
        .collect();
    assert!(settle(cx, |cx| cx.read(|cx| feed.read(cx).pending_count() == 2)));
    assert!(
        click_now(cx, "approval-deny"),
        "a click right as the feed appears is not taken"
    );
    assert_eq!(cx.read(|cx| feed.read(cx).pending_count()), 2);
    assert!(click(cx, "approval-deny"), "after a moment it is");
    assert_eq!(cx.read(|cx| feed.read(cx).pending_count()), 1);
    assert!(
        click_now(cx, "approval-allow"),
        "the second click of a double click"
    );
    assert_eq!(
        cx.read(|cx| feed.read(cx).pending_count()),
        1,
        "the request that slid up was not approved unread"
    );
    assert!(click(cx, "approval-deny"));
    for call in calls {
        let refused = scenario.runtime.block_on(call).ok();
        assert!(
            matches!(refused, Some(Err(moorline_api::KError::UserDenied))),
            "{refused:?}"
        );
    }
}

#[cfg(feature = "fake")]
#[gpui::test]
fn the_demo_command_shows_both_kinds_of_requests(cx: &mut TestAppContext) {
    let Some((scenario, shell, cx)) = open_app(cx, VaultStart::Unlocked) else {
        panic!("the test app did not open");
    };
    let _entered = scenario.runtime.enter();
    let feed = cx.read(|cx| shell.read(cx).feed().clone());
    cx.dispatch_action(crate::workspace::DemoAgentRequests);
    assert!(settle(cx, |cx| cx.read(|cx| feed.read(cx).pending_count() == 2)));
    let grantable: Vec<bool> = cx.read(|cx| {
        feed.read(cx)
            .pending()
            .iter()
            .map(|request| request.grantable)
            .collect()
    });
    assert!(
        grantable.contains(&true) && grantable.contains(&false),
        "{grantable:?}"
    );
    assert!(click(cx, "approval-deny"));
    assert!(click(cx, "approval-deny"));
    assert!(settle(cx, |cx| cx.read(|cx| feed.read(cx).pending_count() == 0)));
}
