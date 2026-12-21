//! The core's questions as dialogs: host keys (a fake connection asks), passwords and
//! keyboard-interactive prompts, forwarded-agent signatures (asked through the app's
//! `Interaction` as `moorline-ssh` asks them).

use super::*;
use moorline_api::interact::{
    AgentSignDecision, AgentSignQuestion, Interaction as _, PromptQuestion,
};
use moorline_testkit::fixtures::ids::WEB_1;

#[gpui::test]
fn a_new_host_key_is_asked_and_trust_once_connects(cx: &mut TestAppContext) {
    let (app, cx) = open_app(cx, VaultStart::Unlocked);
    let _entered = app.runtime.enter();
    let workspace = app
        .workspace(cx)
        .expect("an open vault starts on the workspace");
    // staging is the fixture host without a known key.
    assert!(
        click(cx, "sidebar-host-staging"),
        "staging is in the host column"
    );
    assert!(settle(cx, has_dialog), "the host key question opens");
    assert_eq!(
        active_pane_state(&workspace, cx),
        Some(ShellState::Starting)
    );
    assert!(click(cx, "host-key-once"), "\"only this time\" is drawn");
    let live =
        |cx: &mut VisualTestContext| active_pane_state(&workspace, cx) == Some(ShellState::Running);
    assert!(settle(cx, live), "trusted once: the shell opens");
    assert!(!has_dialog(cx));
}

#[gpui::test]
fn a_rejected_host_key_fails_the_connection(cx: &mut TestAppContext) {
    let (app, cx) = open_app(cx, VaultStart::Unlocked);
    let _entered = app.runtime.enter();
    let workspace = app
        .workspace(cx)
        .expect("an open vault starts on the workspace");
    assert!(click(cx, "sidebar-host-staging"));
    assert!(settle(cx, has_dialog), "the host key question opens");
    assert!(click(cx, "host-key-reject"), "\"reject\" is drawn");
    let failed = |cx: &mut VisualTestContext| {
        matches!(
            active_pane_state(&workspace, cx),
            Some(ShellState::Failed { .. })
        )
    };
    assert!(settle(cx, failed), "a rejected key stops the connection");
}

fn two_prompts() -> PromptQuestion {
    PromptQuestion {
        host: WEB_1,
        name: String::new(),
        instructions: "Second factor\u{202e} required".to_owned(),
        prompts: vec![
            ("Password: ".to_owned(), false),
            ("Code: ".to_owned(), true),
        ],
        initiator: Some("claude-code".to_owned()),
    }
}

#[gpui::test]
fn a_password_prompt_returns_what_was_typed_in_each_field(cx: &mut TestAppContext) {
    let (app, cx) = open_app(cx, VaultStart::Unlocked);
    let _entered = app.runtime.enter();
    let interaction = app.interaction.clone();
    let asked = app
        .runtime
        .spawn(async move { interaction.prompt(two_prompts()).await });
    assert!(settle(cx, has_dialog), "the prompt opens");
    // The first field has the keyboard.
    cx.simulate_input("hunter2");
    assert!(click(cx, "prompt-field-1"), "the second field is drawn");
    cx.simulate_input("424242");
    assert!(click(cx, "prompt-submit"), "\"submit\" is drawn");
    let answers = app.runtime.block_on(asked).expect("the question task ends");
    let typed: Option<Vec<String>> =
        answers.map(|secrets| secrets.iter().map(|s| s.expose().to_owned()).collect());
    assert_eq!(typed, Some(vec!["hunter2".to_owned(), "424242".to_owned()]));
    assert!(settle(cx, |cx| !has_dialog(cx)), "the dialog closes");
}

#[gpui::test]
fn a_cancelled_prompt_answers_nothing(cx: &mut TestAppContext) {
    let (app, cx) = open_app(cx, VaultStart::Unlocked);
    let _entered = app.runtime.enter();
    let interaction = app.interaction.clone();
    let asked = app
        .runtime
        .spawn(async move { interaction.prompt(two_prompts()).await });
    assert!(settle(cx, has_dialog));
    cx.simulate_input("typed then cancelled");
    assert!(click(cx, "prompt-cancel"), "\"cancel\" is drawn");
    let answers = app.runtime.block_on(asked).expect("the question task ends");
    assert!(answers.is_none(), "cancel sends no secret");
}

fn signature() -> AgentSignQuestion {
    AgentSignQuestion {
        forwarding_host: WEB_1,
        key_label: "deploy".to_owned(),
        key_fingerprint: "SHA256:k3y".to_owned(),
        destination: Some("SHA256:dest".to_owned()),
        agent_can_exec: true,
    }
}

#[gpui::test]
fn a_forwarded_agent_signature_can_be_allowed_for_ten_minutes(cx: &mut TestAppContext) {
    let (app, cx) = open_app(cx, VaultStart::Unlocked);
    let _entered = app.runtime.enter();
    let interaction = app.interaction.clone();
    let asked = app
        .runtime
        .spawn(async move { interaction.confirm_agent_signature(signature()).await });
    assert!(settle(cx, has_dialog), "the signature question opens");
    assert!(bounds(cx, "signature-deny").is_some(), "\"deny\" is drawn");
    assert!(
        click(cx, "signature-allow-for"),
        "\"for 10 minutes\" is drawn"
    );
    let decision = app.runtime.block_on(asked).expect("the question task ends");
    assert_eq!(decision, AgentSignDecision::AllowFor { minutes: 10 });
}

#[gpui::test]
fn a_dismissed_signature_question_denies(cx: &mut TestAppContext) {
    let (app, cx) = open_app(cx, VaultStart::Unlocked);
    let _entered = app.runtime.enter();
    let interaction = app.interaction.clone();
    let asked = app
        .runtime
        .spawn(async move { interaction.confirm_agent_signature(signature()).await });
    assert!(settle(cx, has_dialog));
    cx.simulate_keystrokes("escape");
    assert!(settle(cx, |cx| !has_dialog(cx)), "Escape closes it");
    let decision = app.runtime.block_on(asked).expect("the question task ends");
    assert_eq!(decision, AgentSignDecision::Deny);
}
