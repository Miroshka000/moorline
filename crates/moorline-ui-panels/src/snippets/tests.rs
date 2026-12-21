//! The snippets panel on the fake core: pinned first, variables, paste and run, edit, pin.

use super::{SnippetsEvent, SnippetsPanel};
use crate::actions::RunSnippet;
use crate::test_support::{
    draw_both_themes, enter_tokio, init, on_tokio, open, set_area, set_text, wait_until,
};
use gpui::{Entity, TestAppContext, VisualTestContext};
use moorline_testkit::FakeCore;
use moorline_testkit::fixtures::ids;
use std::cell::RefCell;
use std::rc::Rc;

type Pasted = Rc<RefCell<Vec<SnippetsEvent>>>;

fn panel(
    cx: &mut TestAppContext,
) -> (
    FakeCore,
    Entity<SnippetsPanel>,
    Pasted,
    &mut VisualTestContext,
) {
    init(cx);
    let fake = FakeCore::builder().build();
    let core = fake.core.clone();
    let (view, cx) = open(cx, move |window, cx| {
        SnippetsPanel::new(core, Some(ids::WEB_2), window, cx)
    });
    let pasted: Pasted = Rc::default();
    let sink = pasted.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, event: &SnippetsEvent, _| {
            sink.borrow_mut().push(event.clone())
        })
        .detach();
    });
    wait_until(cx, "the demo snippets", |cx| {
        view.read_with(cx, |view, _| view.visible.len() == 3)
    });
    (fake, view, pasted, cx)
}

fn select_named(cx: &mut VisualTestContext, view: &Entity<SnippetsPanel>, name: &str) {
    let cursor = view.read_with(cx, |view, _| {
        view.visible
            .iter()
            .position(|i| view.snippets[*i].name == name)
            .unwrap()
    });
    view.update_in(cx, |view, window, cx| view.select(cursor, window, cx));
}

#[gpui::test]
fn pinned_snippets_come_first(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (_fake, view, _, cx) = panel(cx);
    let first = view.read_with(cx, |view, _| view.selected().map(|s| s.id));
    assert_eq!(first, Some(ids::RESTART_NGINX), "web-2 pins Restart nginx");
}

#[gpui::test]
fn variables_are_filled_before_pasting(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (_fake, view, pasted, cx) = panel(cx);
    select_named(cx, &view, "Tail app log");
    view.update(cx, |view, cx| view.paste(false, cx));
    assert!(
        pasted.borrow().is_empty(),
        "nothing goes out with an empty variable"
    );
    assert!(view.read_with(cx, |view, _| view.notice.is_some()));
    let input = view.read_with(cx, |view, _| {
        assert_eq!(view.variables.len(), 1);
        view.variables[0].1.clone()
    });
    set_text(cx, &input, "50");
    draw_both_themes(cx);
    let list_focus = view.read_with(cx, |view, _| view.list_focus.clone());
    cx.update(|window, cx| window.focus(&list_focus, cx));
    cx.dispatch_action(RunSnippet);
    assert_eq!(
        pasted.borrow().as_slice(),
        [SnippetsEvent::Paste {
            text: "tail -n 50 /var/log/app.log".into(),
            run: true
        }]
    );
}

#[gpui::test]
fn a_new_snippet_is_saved_and_can_be_pinned(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (fake, view, _, cx) = panel(cx);
    view.update_in(cx, |view, window, cx| view.open_editor(None, window, cx));
    let (name, body) = view.read_with(cx, |view, _| {
        let editor = view.editor.as_ref().unwrap();
        (editor.name.clone(), editor.body.clone())
    });
    set_text(cx, &name, "p10 disk");
    set_area(cx, &body, "du -sh {{dir}}");
    draw_both_themes(cx);
    view.update_in(cx, |view, window, cx| view.save_editor(window, cx));
    wait_until(cx, "the saved snippet", |cx| {
        view.read_with(cx, |view, _| view.visible.len() == 4)
    });
    select_named(cx, &view, "p10 disk");
    let id = view.read_with(cx, |view, _| view.selected().unwrap().id);
    view.update_in(cx, |view, window, cx| view.toggle_pin(id, window, cx));
    wait_until(cx, "the pin", |cx| {
        view.read_with(cx, |view, _| view.is_pinned(id))
    });
    let hosts = fake.core.hosts.clone();
    let host = on_tokio(async move { hosts.host(ids::WEB_2).await }).unwrap();
    assert!(
        host.pinned_snippets.contains(&id),
        "{:?}",
        host.pinned_snippets
    );
}

#[gpui::test]
fn the_panel_of_all_hosts_pastes_but_never_runs(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    init(cx);
    let fake = FakeCore::builder().build();
    let core = fake.core.clone();
    let (view, cx) = open(cx, move |window, cx| {
        SnippetsPanel::new(core, None, window, cx)
    });
    let pasted: Pasted = Rc::default();
    let sink = pasted.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, event: &SnippetsEvent, _| {
            sink.borrow_mut().push(event.clone())
        })
        .detach();
    });
    wait_until(cx, "the demo snippets", |cx| {
        view.read_with(cx, |view, _| !view.visible.is_empty())
    });
    select_named(cx, &view, "Restart nginx");
    draw_both_themes(cx);
    assert!(
        !view.read_with(cx, |view, _| view.can_run()),
        "no host, no run"
    );
    let list_focus = view.read_with(cx, |view, _| view.list_focus.clone());
    cx.update(|window, cx| window.focus(&list_focus, cx));
    cx.dispatch_action(RunSnippet);
    let events = pasted.borrow().clone();
    assert_eq!(events.len(), 1);
    assert!(
        matches!(&events[0], SnippetsEvent::Paste { run: false, .. }),
        "{events:?}"
    );
}
