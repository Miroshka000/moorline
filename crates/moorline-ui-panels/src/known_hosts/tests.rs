//! The known hosts page on the fake core: listing, forgetting with a question, the keyboard.

use super::KnownHostsPanel;
use crate::test_support::{click, draw, draw_both_themes, enter_tokio, init, open, wait_until};
use gpui::{Entity, TestAppContext, VisualTestContext};
use moorline_testkit::FakeCore;

/// Demo hosts with a trusted key: every one but `staging`.
const DEMO_KEYS: usize = 5;

fn panel(cx: &mut TestAppContext) -> (FakeCore, Entity<KnownHostsPanel>, &mut VisualTestContext) {
    init(cx);
    let fake = FakeCore::builder().build();
    let core = fake.core.clone();
    let (view, cx) = open(cx, move |window, cx| KnownHostsPanel::new(core, window, cx));
    wait_until(cx, "the demo keys", |cx| {
        view.read_with(cx, |view, _| view.entries.len() == DEMO_KEYS)
    });
    (fake, view, cx)
}

fn endpoints(cx: &mut VisualTestContext, view: &Entity<KnownHostsPanel>) -> Vec<String> {
    view.read_with(cx, |view, _| {
        view.entries.iter().map(|e| e.endpoint.clone()).collect()
    })
}

#[gpui::test]
fn every_key_is_listed_with_its_saved_host(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (_fake, view, cx) = panel(cx);
    let (labels, sorted) = view.read_with(cx, |view, _| {
        let labels: Vec<Option<String>> = view
            .entries
            .iter()
            .map(|entry| view.host_label(entry).map(str::to_owned))
            .collect();
        let mut sorted = view.entries.clone();
        sorted.sort_by(|a, b| a.endpoint.cmp(&b.endpoint));
        (labels, sorted == view.entries)
    });
    assert!(labels.iter().all(Option::is_some), "{labels:?}");
    assert!(!labels.contains(&Some("staging".to_owned())));
    assert!(sorted, "in the order KnownHosts::list gives");
    draw_both_themes(cx);
}

#[gpui::test]
fn forgetting_asks_first_and_cancel_keeps_the_key(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (fake, view, cx) = panel(cx);
    let first = endpoints(cx, &view)[0].clone();

    click(cx, "known-host-forget-0");
    draw(cx);
    let asked = view.read_with(cx, |view, _| view.confirm_forget.clone());
    assert_eq!(asked.map(|place| place.endpoint), Some(first.clone()));
    click(cx, "known-host-forget-confirm-no");
    assert_eq!(
        view.read_with(cx, |view, _| view.confirm_forget.clone()),
        None
    );
    assert_eq!(endpoints(cx, &view).len(), DEMO_KEYS);

    click(cx, "known-host-forget-0");
    draw_both_themes(cx);
    click(cx, "known-host-forget-confirm-yes");
    wait_until(cx, "the key is forgotten", |cx| {
        endpoints(cx, &view).len() == DEMO_KEYS - 1
    });
    assert!(!endpoints(cx, &view).contains(&first));
    let stored = crate::test_support::on_tokio({
        let known = fake.core.known_hosts.clone();
        async move { known.list().await }
    })
    .expect("the fake store lists its keys");
    assert!(stored.iter().all(|entry| entry.endpoint != first));
}

#[gpui::test]
fn arrows_and_delete_ask_about_the_selected_key(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (_fake, view, cx) = panel(cx);
    let focus = view.read_with(cx, |view, _| view.list_focus.clone());
    cx.update(|window, cx| window.focus(&focus, cx));
    cx.simulate_keystrokes("down down delete");
    let second = endpoints(cx, &view)[1].clone();
    let asked = view.read_with(cx, |view, _| view.confirm_forget.clone());
    assert_eq!(asked.map(|place| place.endpoint), Some(second));
    cx.simulate_keystrokes("escape");
    assert_eq!(
        view.read_with(cx, |view, _| view.confirm_forget.clone()),
        None
    );
}

#[gpui::test]
fn a_locked_vault_empties_the_list_and_unlocking_fills_it(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (fake, view, cx) = panel(cx);
    let vault = fake.core.vault.clone();
    crate::test_support::on_tokio(async move { vault.lock().await }).expect("the fake locks");
    wait_until(cx, "the list empties", |cx| endpoints(cx, &view).is_empty());
    let vault = fake.core.vault.clone();
    let password =
        moorline_api::secret::Secret::new(moorline_testkit::FAKE_MASTER_PASSWORD.to_owned());
    crate::test_support::on_tokio(async move { vault.unlock(password, false).await })
        .expect("the fake unlocks");
    wait_until(cx, "the keys come back", |cx| {
        endpoints(cx, &view).len() == DEMO_KEYS
    });
}

#[gpui::test]
fn a_reload_between_the_question_and_the_answer_forgets_the_asked_place(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (fake, view, cx) = panel(cx);
    let second = endpoints(cx, &view)[1].clone();
    click(cx, "known-host-forget-1");
    // Another key lands first in the list (a new trust), the rows move down.
    let known = fake.core.known_hosts.clone();
    let mut early = view.read_with(cx, |view, _| view.entries[0].clone());
    early.host = None;
    early.endpoint = "0.0.0.0:22".to_owned();
    crate::test_support::on_tokio(async move { known.save(early).await }).expect("saved");
    view.update(cx, |view, cx| view.reload(cx));
    wait_until(cx, "the new row", |cx| {
        endpoints(cx, &view).len() == DEMO_KEYS + 1
    });
    click(cx, "known-host-forget-confirm-yes");
    wait_until(cx, "the asked place is gone", |cx| {
        !endpoints(cx, &view).contains(&second)
    });
    assert!(endpoints(cx, &view).contains(&"0.0.0.0:22".to_owned()));
}
