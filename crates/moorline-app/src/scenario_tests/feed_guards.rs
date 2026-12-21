//! The approval feed never answers a request the user did not read: cards stacked above the
//! status line slide whenever one arrives or leaves, so a click aimed at one card can land on
//! another. Each test clicks at the spot a button had before the cards moved.

use super::*;
use crate::workspace::FocusApprovals;
use gpui::Focusable as _;
use moorline_api::KError;
use moorline_api::agent::{ApprovalOutcome, Approver as _};

fn ids(feed: &Entity<ApprovalFeed>, cx: &mut VisualTestContext) -> Vec<String> {
    cx.read(|cx| {
        feed.read(cx)
            .pending()
            .iter()
            .map(|request| request.detail.clone())
            .collect()
    })
}

fn denied(result: Result<KResult<ExecResult>, tokio::task::JoinError>) -> bool {
    matches!(result, Ok(Err(KError::UserDenied)))
}

fn done(result: Result<KResult<ExecResult>, tokio::task::JoinError>) -> bool {
    matches!(result, Ok(Ok(ExecResult::Done(_))))
}

#[gpui::test]
fn a_request_arriving_under_the_pointer_is_not_answered_by_a_click_meant_for_another(
    cx: &mut TestAppContext,
) {
    let (app, cx) = open_app(cx, VaultStart::Unlocked);
    let _entered = app.runtime.enter();
    let feed = app.feed(cx);
    // Dangerous (no grants): [allow][deny]. The one that arrives later offers grants:
    // [allow][10 min][always][deny], so other buttons line up under the old ones.
    let first = app.ask("web-2", "date", true);
    assert!(settle(cx, |cx| pending(&feed, cx) == 1));
    read_for_a_moment(cx);
    let allow = bounds(cx, "approval-allow-0").expect("allow is drawn");
    let deny = bounds(cx, "approval-deny-0").expect("deny is drawn");

    let second = app.ask("web-2", "uptime -p", false);
    assert!(settle(cx, |cx| pending(&feed, cx) == 2));
    assert_ne!(
        bounds(cx, "approval-allow-0"),
        Some(allow),
        "the first card moved up"
    );
    let arrived = bounds(cx, "approval-allow-1").expect("the new card is drawn");
    assert!(
        arrived.contains(&allow.center()),
        "the new card's allow is where the first card's was: {arrived:?} vs {allow:?}"
    );
    click_at(cx, allow.center());
    click_at(cx, deny.center());
    assert_eq!(
        ids(&feed, cx),
        ["date", "uptime -p"],
        "neither click answered anything"
    );

    // A moment later the same spot answers the card that is drawn there now: the delay is what
    // kept the clicks above from answering it.
    read_for_a_moment(cx);
    click_at(cx, allow.center());
    assert_eq!(ids(&feed, cx), ["date"]);
    assert!(done(app.runtime.block_on(second)));
    assert!(click_after_reading(cx, "approval-deny-0"));
    assert!(denied(app.runtime.block_on(first)));
}

#[gpui::test]
fn the_second_click_of_a_double_click_does_not_answer_the_card_sliding_down(
    cx: &mut TestAppContext,
) {
    let (app, cx) = open_app(cx, VaultStart::Unlocked);
    let _entered = app.runtime.enter();
    let feed = app.feed(cx);
    let first = app.ask("web-2", "date", false);
    assert!(settle(cx, |cx| pending(&feed, cx) == 1));
    let second = app.ask("web-2", "uptime -p", false);
    assert!(settle(cx, |cx| pending(&feed, cx) == 2));
    read_for_a_moment(cx);
    let bottom = bounds(cx, "approval-allow-1").expect("the newer card is drawn");

    click_at(cx, bottom.center());
    assert_eq!(
        ids(&feed, cx),
        ["date"],
        "the first click answered the bottom card"
    );
    let slid = bounds(cx, "approval-allow-0").expect("the older card is drawn");
    assert!(
        slid.contains(&bottom.center()),
        "the older card slid down under the pointer: {slid:?} vs {bottom:?}"
    );
    click_at(cx, bottom.center());
    assert_eq!(
        ids(&feed, cx),
        ["date"],
        "the second click did not answer it"
    );

    assert!(done(app.runtime.block_on(second)));
    assert!(click_after_reading(cx, "approval-deny-0"));
    assert!(denied(app.runtime.block_on(first)));
}

#[gpui::test]
fn the_click_that_brings_the_window_to_the_front_answers_nothing(cx: &mut TestAppContext) {
    let (app, cx) = open_app(cx, VaultStart::Unlocked);
    let _entered = app.runtime.enter();
    let feed = app.feed(cx);
    cx.deactivate_window();
    let call = app.ask("web-2", "date", false);
    assert!(settle(cx, |cx| pending(&feed, cx) == 1));
    read_for_a_moment(cx);
    let allow = bounds(cx, "approval-allow-0").expect("allow is drawn");

    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    click_at(cx, allow.center());
    assert_eq!(pending(&feed, cx), 1, "the request is still waiting");
    assert!(click_after_reading(cx, "approval-deny-0"));
    assert!(denied(app.runtime.block_on(call)));
}

#[gpui::test]
fn the_keyboard_leaves_the_feed_with_the_card_it_was_on(cx: &mut TestAppContext) {
    let (app, cx) = open_app(cx, VaultStart::Unlocked);
    let _entered = app.runtime.enter();
    let feed = app.feed(cx);
    let workspace = app
        .workspace(cx)
        .expect("an open vault starts on the workspace");
    let first = app.ask("web-2", "date", false);
    assert!(settle(cx, |cx| pending(&feed, cx) == 1));
    let second = app.ask("web-2", "uptime -p", false);
    assert!(settle(cx, |cx| pending(&feed, cx) == 2));
    read_for_a_moment(cx);

    cx.simulate_keystrokes(keys_of::<FocusApprovals>());
    let first_id = cx.read(|cx| feed.read(cx).pending()[0].id);
    let on_first = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| feed.read(cx).items()[0].allow_focus.is_focused(window))
    };
    assert!(
        settle(cx, on_first),
        "Ctrl/Cmd+Shift+Y focuses the oldest request's allow"
    );

    // The client gives up on the first call while the keyboard is on its "allow".
    let broker = cx.read(|cx| Services::global(cx).approvals.clone());
    broker.withdraw(first_id, ApprovalOutcome::Cancelled);
    assert!(settle(cx, |cx| pending(&feed, cx) == 1));
    let in_workspace_not_feed = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            let still_on_a_card = feed.read(cx).items()[0].allow_focus.is_focused(window);
            let in_workspace = workspace
                .read(cx)
                .focus_handle(cx)
                .contains_focused(window, cx);
            in_workspace && !still_on_a_card
        })
    };
    assert!(
        settle(cx, in_workspace_not_feed),
        "the keyboard went back to the workspace"
    );
    read_for_a_moment(cx);
    cx.simulate_keystrokes("enter space");
    frame(cx);
    assert_eq!(
        ids(&feed, cx),
        ["uptime -p"],
        "Enter did not answer the remaining request"
    );

    assert!(click_after_reading(cx, "approval-deny-0"));
    assert!(denied(app.runtime.block_on(second)));
    assert!(
        app.runtime
            .block_on(first)
            .is_ok_and(|result| result.is_err())
    );
}
