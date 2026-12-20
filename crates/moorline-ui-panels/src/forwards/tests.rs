//! The forwards panel on the fake core: saved and running rows, start, stop, add, delete.

use super::ForwardsPanel;
use super::form::{ForwardField, ForwardType};
use crate::test_support::{
    draw_both_themes, enter_tokio, init, on_tokio, open, set_text, wait_until,
};
use gpui::{Entity, TestAppContext, VisualTestContext};
use moorline_api::forward::ForwardKind;
use moorline_testkit::FakeCore;
use moorline_testkit::fixtures::ids;

fn panel(cx: &mut TestAppContext) -> (FakeCore, Entity<ForwardsPanel>, &mut VisualTestContext) {
    init(cx);
    let fake = FakeCore::builder().build();
    let core = fake.core.clone();
    let (view, cx) = open(cx, move |window, cx| {
        ForwardsPanel::new(core, None, window, cx)
    });
    wait_until(cx, "the saved forwards", |cx| {
        view.read_with(cx, |view, _| view.rows.len() == 2)
    });
    (fake, view, cx)
}

fn running(cx: &mut VisualTestContext, view: &Entity<ForwardsPanel>, label: &str) -> bool {
    view.read_with(cx, |view, _| {
        view.rows
            .iter()
            .find(|row| row.spec.label.as_deref() == Some(label))
            .is_some_and(|row| row.is_running())
    })
}

#[gpui::test]
fn saved_forwards_show_whether_they_run_and_toggle(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (_fake, view, cx) = panel(cx);
    assert!(running(cx, &view, "postgres"), "auto-started with the host");
    assert!(!running(cx, &view, "socks"));
    let socks = view.read_with(cx, |view, _| {
        view.rows
            .iter()
            .find(|r| r.spec.label.as_deref() == Some("socks"))
            .unwrap()
            .spec
            .clone()
    });
    view.update(cx, |view, cx| view.start(socks, cx));
    wait_until(cx, "socks runs", |cx| running(cx, &view, "socks"));
    view.update(cx, |view, cx| view.stop(ids::POSTGRES_TUNNEL, cx));
    wait_until(cx, "postgres stops", |cx| !running(cx, &view, "postgres"));
    assert_eq!(
        view.read_with(cx, |view, _| view.rows.len()),
        2,
        "stopped forwards stay listed"
    );
}

#[gpui::test]
fn a_new_forward_is_checked_saved_and_started(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (fake, view, cx) = panel(cx);
    view.update_in(cx, |view, window, cx| view.open_form(window, cx));
    view.update_in(cx, |view, window, cx| view.submit(window, cx));
    let errors = view.read_with(cx, |view, _| view.form.as_ref().unwrap().errors.clone());
    assert!(errors.contains(&ForwardField::Host) && errors.contains(&ForwardField::BindPort));
    draw_both_themes(cx);
    let form = view.read_with(cx, |view, _| {
        let form = view.form.as_ref().unwrap();
        (
            form.host.clone(),
            form.bind_port.clone(),
            form.target_host.clone(),
            form.target_port.clone(),
            form.label.clone(),
        )
    });
    form.0.update_in(cx, |select, window, cx| {
        select.set_selected_value(&ids::WEB_1, window, cx)
    });
    set_text(cx, &form.1, "18080");
    set_text(cx, &form.2, "127.0.0.1");
    set_text(cx, &form.3, "8080");
    set_text(cx, &form.4, "p10-web");
    view.update(cx, |view, _| {
        view.form.as_mut().unwrap().kind = ForwardType::Local
    });
    view.update_in(cx, |view, window, cx| view.submit(window, cx));
    wait_until(cx, "the new forward runs", |cx| {
        running(cx, &view, "p10-web")
    });
    assert!(view.read_with(cx, |view, _| view.form.is_none()));
    let store = fake.core.hosts.clone();
    let saved = on_tokio(async move { store.forwards().await }).unwrap();
    let (id, spec) = saved
        .iter()
        .find(|(_, s)| s.label.as_deref() == Some("p10-web"))
        .cloned()
        .unwrap();
    assert_eq!(spec.host, ids::WEB_1);
    assert!(matches!(
        spec.kind,
        ForwardKind::Local {
            bind_port: 18080,
            target_port: 8080,
            ..
        }
    ));
    let row = view.read_with(cx, |view, _| {
        view.rows
            .iter()
            .find(|r| r.saved == Some(id))
            .cloned()
            .unwrap()
    });
    view.update(cx, |view, cx| view.delete(&row, cx));
    wait_until(cx, "the forward is gone", |cx| {
        view.read_with(cx, |view, _| {
            view.rows
                .iter()
                .all(|r| r.spec.label.as_deref() != Some("p10-web"))
        })
    });
}
