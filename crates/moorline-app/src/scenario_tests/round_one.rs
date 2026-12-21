//! The round 1 scenario of PLAN.md (P9) on `FakeCore`: create the vault → see the hosts → open
//! a terminal → split → palette → change a host's mode, "no questions" only after a confirmation
//! → add a rule → answer agent requests with and without grants (a command with `\u{202e}` and
//! a newline shown escaped). Every step goes through what a person uses: typing, shortcuts and
//! clicks where things are drawn.

use super::*;
use crate::prefs::Prefs;
use crate::settings_ui::SettingsView;
use crate::workspace::{NextAgentMode, PaneContent, SplitRight, TogglePalette};
use gpui::Focusable as _;
use moorline_api::store::VaultStatus;
use moorline_testkit::FAKE_MASTER_PASSWORD;
use moorline_testkit::fixtures::ids::{WEB_1, WEB_2};

#[gpui::test]
fn the_round_one_scenario_runs_on_fake_core(cx: &mut TestAppContext) {
    let (app, cx) = open_app(cx, VaultStart::Uninitialized);
    let _entered = app.runtime.enter();

    create_the_vault(&app, cx);
    let workspace = app.workspace(cx).expect("the vault opens on the workspace");
    let hosts_loaded = |cx: &mut VisualTestContext| {
        cx.read(|cx| workspace.read(cx).directory().read(cx).hosts().len() == 6)
    };
    assert!(settle(cx, hosts_loaded), "the fixture hosts load");

    open_split_and_switch(&workspace, cx);
    switch_web_1_to_no_questions(&app, &workspace, cx);
    add_a_rule_in_the_settings(&app, &workspace, cx);
    answer_agent_requests(&app, &workspace, cx);
}

/// Step 1: a fresh install creates the vault: the password typed twice, then "Create".
fn create_the_vault(app: &TestApp, cx: &mut VisualTestContext) {
    let unlock = cx
        .read(|cx| app.shell.read(cx).unlock_view().cloned())
        .expect("a new install starts on the create-vault screen");
    assert!(cx.read(|cx| unlock.read(cx).is_creating()));
    assert!(click(cx, "unlock-password"), "the password field is drawn");
    cx.simulate_input(FAKE_MASTER_PASSWORD);
    assert!(click(cx, "unlock-repeat"), "the repeat field is drawn");
    cx.simulate_input(FAKE_MASTER_PASSWORD);
    assert!(click(cx, "unlock-submit"), "the create button is drawn");
    assert!(
        settle(cx, |cx| app.workspace(cx).is_some()),
        "the vault opens"
    );
    assert_eq!(app.fake.core.vault.status(), VaultStatus::Unlocked);
}

/// Steps 2–5: a click on web-1 in the host column opens its terminal, Ctrl+Shift+D (Cmd+D)
/// splits it, the palette (Ctrl+Shift+K, Cmd+K) finds web-2 by name and opens it, Ctrl/Cmd+1
/// goes back to web-1. The terminal has the keyboard all along: these chords pass it by.
fn open_split_and_switch(workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    let live =
        |cx: &mut VisualTestContext| active_pane_state(workspace, cx) == Some(ShellState::Running);
    assert!(
        click(cx, "sidebar-host-web-1"),
        "web-1 is in the host column"
    );
    assert!(settle(cx, live), "the terminal connects");

    cx.simulate_keystrokes(keys_of::<SplitRight>());
    let split = |cx: &mut VisualTestContext| {
        cx.read(|cx| {
            let tabs = workspace.read(cx).tabs();
            tabs.active().is_some_and(|tab| tab.grid.len() == 2)
        })
    };
    assert!(settle(cx, split), "the split adds a pane");
    assert!(settle(cx, live), "the new pane connects too");

    cx.simulate_keystrokes(keys_of::<TogglePalette>());
    assert!(
        cx.read(|cx| workspace.read(cx).palette().is_some()),
        "the palette opens"
    );
    cx.simulate_input("web-2");
    cx.simulate_keystrokes("enter");
    let on_web_2 = |cx: &mut VisualTestContext| {
        cx.read(|cx| {
            let workspace = workspace.read(cx);
            workspace.palette().is_none()
                && workspace.tabs().len() == 2
                && workspace.tabs().active().and_then(|tab| tab.host(cx)) == Some(WEB_2)
        })
    };
    assert!(settle(cx, on_web_2), "the palette ran its entry and closed");
    cx.simulate_keystrokes("secondary-1");
    let on_web_1 = |cx: &mut VisualTestContext| {
        cx.read(|cx| {
            workspace
                .read(cx)
                .tabs()
                .active()
                .and_then(|tab| tab.host(cx))
        }) == Some(WEB_1)
    };
    assert!(settle(cx, on_web_1), "Ctrl/Cmd+1 selects the first tab");
}

/// Step 6: Ctrl+Shift+A (Cmd+Shift+A) on web-1 (auto edits) asks before "no questions": "cancel" and Enter
/// change nothing, only the confirm button does; the change is audited as the user's.
fn switch_web_1_to_no_questions(
    app: &TestApp,
    workspace: &Entity<Workspace>,
    cx: &mut VisualTestContext,
) {
    assert_eq!(host_mode(workspace, WEB_1, cx), Some(AgentMode::AutoEdits));
    let pane_focused = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            let workspace = workspace.read(cx);
            let pane = workspace.tabs().active().and_then(|tab| tab.focused());
            pane.is_some_and(|pane| pane.focus_handle(cx).is_focused(window))
        })
    };
    assert!(settle(cx, pane_focused), "the terminal has the keyboard");

    cx.simulate_keystrokes(keys_of::<NextAgentMode>());
    assert!(has_dialog(cx), "a confirmation opens");
    assert!(click(cx, "confirm-cancel"), "\"cancel\" is drawn");
    assert!(settle(cx, |cx| !has_dialog(cx)), "cancel closes it");
    assert_eq!(host_mode(workspace, WEB_1, cx), Some(AgentMode::AutoEdits));

    cx.simulate_keystrokes(keys_of::<NextAgentMode>());
    assert!(has_dialog(cx));
    cx.simulate_keystrokes("enter");
    frame(cx);
    assert_eq!(
        host_mode(workspace, WEB_1, cx),
        Some(AgentMode::AutoEdits),
        "Enter does not loosen permissions"
    );
    if !has_dialog(cx) {
        cx.simulate_keystrokes(keys_of::<NextAgentMode>());
    }
    assert!(click(cx, "confirm-ok"), "the confirm button is drawn");
    assert!(
        settle(cx, |cx| host_mode(workspace, WEB_1, cx)
            == Some(AgentMode::Bypass)),
        "confirmed: web-1 runs without questions"
    );
    let audit = app.runtime.block_on(app.fake.core.audit.tail(1, None));
    let last = audit.expect("the audit log reads").pop().map(|e| e.record);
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
}

/// Step 7: the settings button of the host column opens the settings; "Agent settings" from the
/// palette shows the rules; a deny rule is typed and added with its button.
fn add_a_rule_in_the_settings(
    app: &TestApp,
    workspace: &Entity<Workspace>,
    cx: &mut VisualTestContext,
) {
    assert!(
        click(cx, "sidebar-settings"),
        "the settings button is drawn"
    );
    let settings = |cx: &mut VisualTestContext| -> Option<Entity<SettingsView>> {
        cx.read(|cx| match workspace.read(cx).tabs().active()?.focused()? {
            PaneContent::Settings(settings) => Some(settings.clone()),
            PaneContent::Terminal(_) | PaneContent::Page(_) => None,
        })
    };
    assert!(
        settle(cx, |cx| settings(cx).is_some()),
        "the settings tab opens"
    );
    assert!(
        settle(cx, |cx| cx.read(|cx| Prefs::agent(cx).is_some())),
        "agent settings load"
    );
    cx.simulate_keystrokes(keys_of::<TogglePalette>());
    cx.simulate_input("rules");
    cx.simulate_keystrokes("enter");
    assert!(
        settle(cx, |cx| cx.debug_bounds("rule-text").is_some()),
        "\"Agent settings\" shows the rules"
    );
    assert!(click(cx, "rule-text"), "the rule field is drawn");
    cx.simulate_input("exec(shutdown *)");
    assert!(click(cx, "rule-add"), "\"add\" is drawn");
    let view = settings(cx).expect("still on the settings");
    let rules = cx.read(|cx| view.read(cx).rules().clone());
    let saved = |cx: &mut VisualTestContext| {
        let stored = app.runtime.block_on(app.fake.core.hosts.agent_settings());
        stored.is_ok_and(|s| s.rules.iter().any(|r| r.to_string() == "exec(shutdown *)"))
            && cx.read(|cx| rules.read(cx).error().is_none())
    };
    assert!(settle(cx, saved), "the rule is saved in the vault");
}

/// Step 8: a grantable request (web-2 asks for free-form commands) with a bidi override and a
/// newline, drawn escaped and answered "for 10 minutes"; then a Dangerous one without grants
/// (web-1 is in "no questions", Dangerous still asks): only "allow" and "deny", "allow" lets it
/// run once.
fn answer_agent_requests(app: &TestApp, workspace: &Entity<Workspace>, cx: &mut VisualTestContext) {
    let feed = app.feed(cx);
    let command = "echo safe\u{202e}fdsa\nls /srv";
    let grantable = app.ask("web-2", command, false);
    assert!(
        settle(cx, |cx| pending(&feed, cx) == 1),
        "the request shows"
    );
    let (request, drawn) = cx.read(|cx| {
        let item = &feed.read(cx).items()[0];
        let drawn: Vec<String> = item
            .lines
            .iter()
            .map(|(text, _)| text.to_string())
            .collect();
        (item.request.clone(), drawn)
    });
    assert!(
        request.grantable,
        "a plain command on an ask host offers grants"
    );
    assert_eq!(
        request.detail, command,
        "the exact command is in the request"
    );
    assert_eq!(
        drawn,
        ["echo safe\\u{202e}fdsa\\n", "ls /srv"],
        "the card draws the override and the newline as escapes, the newline also ends a line"
    );
    assert!(
        bounds(cx, "approval-always-0").is_some(),
        "\"always\" is offered"
    );
    assert!(
        click_after_reading(cx, "approval-allow-for-0"),
        "\"for 10 minutes\" is drawn"
    );
    let result = app.runtime.block_on(grantable).ok();
    assert!(
        matches!(result, Some(Ok(ExecResult::Done(_)))),
        "{result:?}"
    );

    // `sudo` makes a call Dangerous (the fake agent has no danger patterns; P6 has).
    let dangerous = app.ask("web-1", "systemctl restart nginx", true);
    assert!(
        settle(cx, |cx| pending(&feed, cx) == 1),
        "the dangerous request shows"
    );
    let shown = cx.read(|cx| feed.read(cx).pending()[0].clone());
    assert!(!shown.grantable, "a dangerous command offers no grant");
    assert!(shown.hosts.iter().any(|h| h.id == WEB_1));
    assert!(
        bounds(cx, "approval-allow-for-0").is_none(),
        "no grant buttons"
    );
    assert!(cx.debug_bounds("approval-always-0").is_none());
    assert!(
        click_after_reading(cx, "approval-allow-0"),
        "\"allow\" is drawn"
    );
    let result = app.runtime.block_on(dangerous).ok();
    assert!(matches!(result, Some(Ok(_))), "allowed once: {result:?}");
    assert_eq!(pending(&feed, cx), 0, "answered requests leave the feed");

    let again = app
        .runtime
        .block_on(app.fake.core.agent.exec(&claude(), exec("web-2", command)));
    assert!(again.is_ok(), "the 10-minute grant covers the same command");
    assert_eq!(pending(&feed, cx), 0);
    assert!(host_mode(workspace, WEB_2, cx).is_some());
}
