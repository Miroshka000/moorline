//! The host editor on the fake core: filled from the vault, checked, saved with a proxy password,
//! Bypass only after confirmation, new and deleted hosts.

use super::form::HostProblem;
use super::proxy::ProxyType;
use super::{HostEditor, HostEditorEvent};
use crate::actions::Save;
use crate::test_support::{
    draw_both_themes, enter_tokio, init, on_tokio, open, set_text, wait_until,
};
use gpui::{Entity, TestAppContext, VisualTestContext};
use moorline_api::agent::AgentMode;
use moorline_api::ids::HostId;
use moorline_api::model::{Host, IdentityKind, ProxySpec};
use moorline_testkit::FakeCore;
use moorline_testkit::fixtures::ids;
use std::cell::RefCell;
use std::rc::Rc;

type Events = Rc<RefCell<Vec<HostEditorEvent>>>;

fn editor(
    cx: &mut TestAppContext,
    host: Option<HostId>,
) -> (FakeCore, Entity<HostEditor>, Events, &mut VisualTestContext) {
    init(cx);
    let fake = FakeCore::builder().build();
    let core = fake.core.clone();
    let (view, cx) = open(cx, move |window, cx| {
        HostEditor::new(core, host, window, cx)
    });
    let events: Events = Rc::default();
    let sink = events.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, event: &HostEditorEvent, _| {
            sink.borrow_mut().push(event.clone())
        })
        .detach();
    });
    wait_until(cx, "the host", |cx| {
        view.read_with(cx, |view, _| view.base.is_some())
    });
    (fake, view, events, cx)
}

fn stored(fake: &FakeCore, id: HostId) -> Host {
    let hosts = fake.core.hosts.clone();
    on_tokio(async move { hosts.host(id).await }).unwrap()
}

fn saved(cx: &mut VisualTestContext, events: &Events) {
    wait_until(cx, "the save", |_| {
        events
            .borrow()
            .iter()
            .any(|e| matches!(e, HostEditorEvent::Saved(_)))
    });
}

#[gpui::test]
fn the_form_shows_the_host_and_saves_a_change(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (fake, view, events, cx) = editor(cx, Some(ids::DB_1));
    let (address, port, jumps) = view.read_with(cx, |view, cx| {
        let inputs = &view.inputs;
        (
            inputs.address.read(cx).value(),
            inputs.port.clone(),
            inputs.jump_hosts.clone(),
        )
    });
    assert_eq!(address, "10.0.2.21");
    assert_eq!(jumps, [ids::BASTION]);
    set_text(cx, &port, "2200");
    let focus = view.read_with(cx, |view, _| view.focus.clone());
    cx.update(|window, cx| window.focus(&focus, cx));
    cx.dispatch_action(Save);
    saved(cx, &events);
    let host = stored(&fake, ids::DB_1);
    assert_eq!(host.port, 2200);
    assert_eq!(host.jump_hosts, [ids::BASTION]);
}

#[gpui::test]
fn wrong_fields_are_marked_and_nothing_is_saved(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (fake, view, events, cx) = editor(cx, Some(ids::WEB_1));
    let (port, color) = view.read_with(cx, |view, _| {
        (view.inputs.port.clone(), view.inputs.color.clone())
    });
    set_text(cx, &port, "99999");
    set_text(cx, &color, "blue");
    view.update_in(cx, |view, window, cx| view.save(window, cx));
    let problems = view.read_with(cx, |view, _| view.problems.clone());
    assert_eq!(problems, [HostProblem::Port, HostProblem::Color]);
    assert!(events.borrow().is_empty());
    assert_eq!(stored(&fake, ids::WEB_1).port, 22);
}

#[gpui::test]
fn bypass_needs_a_confirmation(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (fake, view, events, cx) = editor(cx, Some(ids::WEB_2));
    view.update(cx, |view, cx| {
        view.choose_mode(AgentMode::Bypass, false, cx)
    });
    assert!(view.read_with(cx, |view, _| view.confirm_bypass));
    draw_both_themes(cx);
    assert_eq!(
        view.read_with(cx, |view, _| view.inputs.agent_mode),
        AgentMode::Ask
    );
    view.update(cx, |view, cx| view.choose_mode(AgentMode::Bypass, true, cx));
    view.update_in(cx, |view, window, cx| view.save(window, cx));
    saved(cx, &events);
    assert_eq!(stored(&fake, ids::WEB_2).agent_mode, AgentMode::Bypass);
}

#[gpui::test]
fn a_new_proxy_password_becomes_a_password_identity(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (fake, view, events, cx) = editor(cx, Some(ids::STAGING));
    view.update(cx, |view, cx| view.set_proxy_type(ProxyType::Socks5, cx));
    let inputs = view.read_with(cx, |view, _| {
        let i = &view.inputs;
        (
            i.proxy_address.clone(),
            i.proxy_port.clone(),
            i.proxy_username.clone(),
            i.proxy_password.clone(),
        )
    });
    set_text(cx, &inputs.0, "proxy.corp");
    set_text(cx, &inputs.1, "1080");
    set_text(cx, &inputs.2, "me");
    set_text(cx, &inputs.3, "p10-proxy-secret");
    draw_both_themes(cx);
    view.update_in(cx, |view, window, cx| view.save(window, cx));
    saved(cx, &events);
    let host = stored(&fake, ids::STAGING);
    let Some(ProxySpec::Socks5(server)) = host.proxy else {
        panic!("{:?}", host.proxy);
    };
    assert_eq!((server.address.as_str(), server.port), ("proxy.corp", 1080));
    let identity = server.identity.expect("the password identity");
    let identities = fake.core.identities.clone();
    let all = on_tokio(async move { identities.identities().await }).unwrap();
    let kind = all
        .iter()
        .find(|i| i.id == identity)
        .map(|i| i.kind.clone());
    assert_eq!(kind, Some(IdentityKind::Password));
    let cleared = view.read_with(cx, |view, cx| view.inputs.proxy_password.read(cx).value());
    assert!(cleared.is_empty(), "the typed password leaves the form");
}

#[gpui::test]
fn a_new_host_is_created_then_deleted(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (fake, view, events, cx) = editor(cx, None);
    let (address, username) = view.read_with(cx, |view, _| {
        (view.inputs.address.clone(), view.inputs.username.clone())
    });
    set_text(cx, &address, "p10.example.net");
    set_text(cx, &username, "ops");
    view.update_in(cx, |view, window, cx| view.save(window, cx));
    saved(cx, &events);
    let Some(HostEditorEvent::Saved(id)) = events.borrow().first().cloned() else {
        panic!("no save event");
    };
    let host = stored(&fake, id);
    assert_eq!(
        (host.label.as_str(), host.agent_mode),
        ("p10.example.net", AgentMode::ReadOnly)
    );
    wait_until(cx, "the editor switches to the saved host", |cx| {
        view.read_with(cx, |view, _| !view.is_new)
    });
    view.update(cx, |view, cx| view.delete(cx));
    wait_until(cx, "the delete", |_| {
        events.borrow().contains(&HostEditorEvent::Deleted(id))
    });
}

#[gpui::test]
fn a_sign_in_password_becomes_the_hosts_password_identity(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (fake, view, events, cx) = editor(cx, Some(ids::STAGING));
    let password = view.read_with(cx, |view, _| view.inputs.password.clone());
    set_text(cx, &password, "i2-sign-in-secret");
    draw_both_themes(cx);
    view.update_in(cx, |view, window, cx| view.save(window, cx));
    saved(cx, &events);
    let identity = stored(&fake, ids::STAGING)
        .identity
        .expect("the host signs in with the new identity");
    let identities = fake.core.identities.clone();
    let all = on_tokio(async move { identities.identities().await }).unwrap();
    let kind = all
        .iter()
        .find(|i| i.id == identity)
        .map(|i| i.kind.clone());
    assert_eq!(kind, Some(IdentityKind::Password));
    let cleared = view.read_with(cx, |view, cx| view.inputs.password.read(cx).value());
    assert!(cleared.is_empty(), "the typed password leaves the form");
}
