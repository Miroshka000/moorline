//! The import wizard on the fake core (its importer always shows the demo preview).

use super::{ImportEvent, ImportWizard};
use crate::test_support::{draw_both_themes, enter_tokio, init, on_tokio, open, wait_until};
use gpui::TestAppContext;
use moorline_api::model::IdentityKind;
use moorline_testkit::FakeCore;
use std::cell::RefCell;
use std::rc::Rc;

#[gpui::test]
fn previewed_hosts_are_imported_with_the_jump_hosts_they_need(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    init(cx);
    let fake = FakeCore::builder().build();
    let core = fake.core.clone();
    let (view, cx) = open(cx, move |window, cx| ImportWizard::new(core, window, cx));
    let home = tempfile::tempdir().unwrap();
    view.update(cx, |view, _| view.home = Some(home.path().to_owned()));
    let events: Rc<RefCell<Vec<ImportEvent>>> = Rc::default();
    let sink = events.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, event: &ImportEvent, _| {
            sink.borrow_mut().push(event.clone())
        })
        .detach();
    });
    view.update(cx, |view, cx| view.preview(cx));
    wait_until(cx, "the preview", |cx| {
        view.read_with(cx, |view, _| view.choice.is_some())
    });
    draw_both_themes(cx);
    view.update(cx, |view, cx| {
        let choice = view.choice.as_mut().unwrap();
        assert_eq!(choice.preview.hosts.len(), 3);
        // Uncheck the gateway: `app` jumps through it, so it comes along anyway.
        choice.toggle_host(0);
        cx.notify();
    });
    view.update(cx, |view, cx| view.import(cx));
    wait_until(cx, "the import", |cx| {
        view.read_with(cx, |view, _| view.done.is_some())
    });
    assert_eq!(
        events.borrow().as_slice(),
        [ImportEvent::Imported { hosts: 3, keys: 2 }]
    );
    assert!(view.read_with(cx, |view, _| {
        view.notice.as_ref().is_some_and(|n| n.text.contains("gw"))
    }));
    let (store, identities) = (fake.core.hosts.clone(), fake.core.identities.clone());
    let (hosts, identities) =
        on_tokio(async move { (store.hosts().await, identities.identities().await) });
    let hosts = hosts.unwrap();
    for label in ["gw", "10.1.0.5", "app"] {
        assert!(hosts.iter().any(|h| h.label == label), "{label}");
    }
    let key_files: Vec<String> = identities
        .unwrap()
        .into_iter()
        .filter_map(|i| match i.kind {
            IdentityKind::KeyFile { path, .. } => Some(path),
            _ => None,
        })
        .collect();
    assert_eq!(key_files.len(), 2);
    assert!(
        key_files
            .iter()
            .all(|path| path.starts_with(&*home.path().to_string_lossy())),
        "{key_files:?}"
    );
}

#[gpui::test]
fn a_second_preview_marks_what_is_already_saved(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    init(cx);
    let fake = FakeCore::builder().build();
    let core = fake.core.clone();
    let (view, cx) = open(cx, move |window, cx| ImportWizard::new(core, window, cx));
    let home = tempfile::tempdir().unwrap();
    view.update(cx, |view, _| view.home = Some(home.path().to_owned()));
    view.update(cx, |view, cx| view.preview(cx));
    wait_until(cx, "the preview", |cx| {
        view.read_with(cx, |view, _| view.choice.is_some())
    });
    view.update(cx, |view, cx| view.import(cx));
    wait_until(cx, "the import", |cx| {
        view.read_with(cx, |view, _| view.done.is_some())
    });
    view.update(cx, |view, cx| view.preview(cx));
    wait_until(cx, "the second preview", |cx| {
        view.read_with(cx, |view, _| view.choice.is_some())
    });
    let (duplicates, checked, keys) = view.read_with(cx, |view, _| {
        let choice = view.choice.as_ref().unwrap();
        (
            choice.duplicates.len(),
            choice.hosts.len(),
            choice.key_files.len(),
        )
    });
    assert_eq!(
        (duplicates, checked, keys),
        (3, 0, 0),
        "nothing is offered twice"
    );
}
