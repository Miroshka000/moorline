//! Sign-in passwords typed into the host editor: saved as the host's password identity, and a
//! new one replaces the identity the editor made before.

use super::tests::{Events, editor, saved, stored};
use super::{HostEditor, HostEditorEvent};
use crate::test_support::{draw_both_themes, enter_tokio, on_tokio, set_text};
use gpui::{Entity, TestAppContext, VisualTestContext};
use moorline_api::ids::{HostId, IdentityId};
use moorline_api::model::{Identity, IdentityKind};
use moorline_testkit::FakeCore;
use moorline_testkit::fixtures::ids;

fn identities(fake: &FakeCore) -> Vec<Identity> {
    let store = fake.core.identities.clone();
    on_tokio(async move { store.identities().await }).unwrap()
}

/// Types `password`, saves and returns the host's identity after the save.
fn save_password(
    fake: &FakeCore,
    view: &Entity<HostEditor>,
    events: &Events,
    password: &str,
    cx: &mut VisualTestContext,
) -> IdentityId {
    events.borrow_mut().clear();
    let input = view.read_with(cx, |view, _| view.inputs.password.clone());
    set_text(cx, &input, password);
    view.update_in(cx, |view, window, cx| view.save(window, cx));
    saved(cx, events);
    let cleared = view.read_with(cx, |view, cx| view.inputs.password.read(cx).value());
    assert!(cleared.is_empty(), "the typed password leaves the form");
    stored(fake, ids::STAGING)
        .identity
        .expect("the host signs in with the new identity")
}

fn wait_for_load(view: &Entity<HostEditor>, id: HostId, cx: &mut VisualTestContext) {
    crate::test_support::wait_until(cx, "the saved host reloads", |cx| {
        view.read_with(cx, |view, _| {
            view.base.as_ref().map(|host| host.id) == Some(id) && !view.saving
        })
    });
}

#[gpui::test]
fn a_sign_in_password_becomes_the_hosts_password_identity(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (fake, view, events, cx) = editor(cx, Some(ids::STAGING));
    draw_both_themes(cx);
    let identity = save_password(&fake, &view, &events, "i2-sign-in-secret", cx);
    let kind = identities(&fake)
        .into_iter()
        .find(|i| i.id == identity)
        .map(|i| i.kind);
    assert_eq!(kind, Some(IdentityKind::Password));
}

#[gpui::test]
fn a_new_password_replaces_the_one_the_editor_made(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (fake, view, events, cx) = editor(cx, Some(ids::STAGING));
    let before = identities(&fake).len();
    let first = save_password(&fake, &view, &events, "i2-first-secret", cx);
    wait_for_load(&view, ids::STAGING, cx);
    let second = save_password(&fake, &view, &events, "i2-second-secret", cx);
    assert_ne!(first, second);
    let after = identities(&fake);
    assert!(after.iter().any(|i| i.id == second));
    assert!(
        after.iter().all(|i| i.id != first),
        "the first password identity is gone"
    );
    assert_eq!(
        after.len(),
        before + 1,
        "one password identity for the host"
    );
    assert!(
        events
            .borrow()
            .iter()
            .any(|e| matches!(e, HostEditorEvent::Saved(id) if *id == ids::STAGING))
    );
}

#[gpui::test]
fn a_password_does_not_delete_a_chosen_key(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (fake, view, events, cx) = editor(cx, Some(ids::WEB_1));
    let key = stored(&fake, ids::WEB_1)
        .identity
        .expect("web-1 signs in with a key");
    let input = view.read_with(cx, |view, _| view.inputs.password.clone());
    set_text(cx, &input, "i2-web-secret");
    view.update_in(cx, |view, window, cx| view.save(window, cx));
    saved(cx, &events);
    let after = identities(&fake);
    assert!(
        after.iter().any(|i| i.id == key),
        "an identity the user chose is not the editor's to delete"
    );
    assert_ne!(stored(&fake, ids::WEB_1).identity, Some(key));
}
