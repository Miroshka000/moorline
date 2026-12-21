//! Showing and copying saved passwords.

use super::reveal::{COPIED_FOR, SHOWN_FOR};
use super::{KeyManager, KeyManagerEvent, SavedPasswords};
use crate::test_support::{click, draw_both_themes, enter_tokio, init, on_tokio, open, wait_until};
use gpui::{ClipboardItem, Entity, TestAppContext, VisualTestContext};
use moorline_api::model::{Identity, IdentityKind};
use moorline_api::secret::Secret;
use moorline_testkit::FakeCore;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

const SECRET: &str = "correct horse battery";

type Heard = Rc<RefCell<Vec<KeyManagerEvent>>>;

/// The page over a vault that also has the password `mine`; `may_read` as in the app's window.
fn page(
    may_read: bool,
    cx: &mut TestAppContext,
) -> (FakeCore, Entity<KeyManager>, Heard, &mut VisualTestContext) {
    init(cx);
    let fake = FakeCore::builder().build();
    let store = fake.core.identities.clone();
    on_tokio(async move {
        store
            .add_identity(
                "mine".to_owned(),
                IdentityKind::Password,
                None,
                Some(Secret::new(SECRET.to_owned())),
            )
            .await
            .unwrap();
    });
    let core = fake.core.clone();
    let passwords = may_read.then(|| SavedPasswords::new(fake.identities.clone()));
    let (view, cx) = open(cx, move |window, cx| {
        KeyManager::new(core, None, passwords, window, cx)
    });
    wait_until(cx, "the identities", |cx| {
        view.read_with(cx, |view, _| view.identities.len() == 4)
    });
    let heard: Heard = Rc::default();
    let sink = heard.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, event: &KeyManagerEvent, _| {
            sink.borrow_mut().push(event.clone());
        })
        .detach();
    });
    (fake, view, heard, cx)
}

fn mine(view: &Entity<KeyManager>, cx: &mut VisualTestContext) -> (usize, Identity) {
    view.read_with(cx, |view, _| {
        let index = view.identities.iter().position(|i| i.label == "mine");
        let index = index.expect("it is listed");
        (index, view.identities[index].clone())
    })
}

fn on_screen(view: &Entity<KeyManager>, cx: &mut VisualTestContext) -> Option<String> {
    let (_, identity) = mine(view, cx);
    view.read_with(cx, |view, _| {
        let shown = view.shown_password(identity.id);
        shown.map(|secret| secret.expose().to_owned())
    })
}

fn clipboard(cx: &mut VisualTestContext) -> Option<String> {
    cx.read_from_clipboard().and_then(|item| item.text())
}

/// Selects the row (its buttons take clicks then) and presses `button` in it.
fn press(view: &Entity<KeyManager>, button: &str, cx: &mut VisualTestContext) {
    let (index, _) = mine(view, cx);
    view.update(cx, |view, cx| {
        view.cursor = Some(index);
        cx.notify();
    });
    click(cx, &format!("{button}-{index}"));
}

#[gpui::test]
fn the_eye_shows_a_password_and_hides_it_again(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (_fake, view, heard, cx) = page(true, cx);
    assert_eq!(on_screen(&view, cx), None, "nothing shows by itself");
    press(&view, "key-show", cx);
    wait_until(cx, "the password", |cx| on_screen(&view, cx).is_some());
    assert_eq!(on_screen(&view, cx).as_deref(), Some(SECRET));
    draw_both_themes(cx);
    press(&view, "key-show", cx);
    assert_eq!(on_screen(&view, cx), None);
    let heard = heard.borrow();
    assert!(matches!(&heard[..], [KeyManagerEvent::PasswordShown { label }] if label == "mine"));
    assert!(
        !format!("{heard:?}").contains(SECRET),
        "events never have it"
    );
}

#[gpui::test]
fn a_shown_password_goes_by_itself(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (_fake, view, _, cx) = page(true, cx);
    press(&view, "key-show", cx);
    wait_until(cx, "the password", |cx| on_screen(&view, cx).is_some());
    cx.executor()
        .advance_clock(SHOWN_FOR - Duration::from_secs(1));
    assert!(on_screen(&view, cx).is_some());
    cx.executor().advance_clock(Duration::from_secs(2));
    cx.run_until_parked();
    assert_eq!(on_screen(&view, cx), None);
}

#[gpui::test]
fn locking_the_vault_takes_the_password_off_the_screen(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (fake, view, _, cx) = page(true, cx);
    press(&view, "key-show", cx);
    wait_until(cx, "the password", |cx| on_screen(&view, cx).is_some());
    let vault = fake.core.vault.clone();
    on_tokio(async move { vault.lock().await.unwrap() });
    wait_until(cx, "an empty screen", |cx| on_screen(&view, cx).is_none());
    press(&view, "key-show", cx);
    wait_until(cx, "the reason", |cx| {
        view.read_with(cx, |view, _| view.notice.is_some())
    });
    assert_eq!(on_screen(&view, cx), None, "a locked vault shows nothing");
}

#[gpui::test]
fn a_copied_password_leaves_the_clipboard(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (_fake, view, heard, cx) = page(true, cx);
    press(&view, "key-copy", cx);
    wait_until(cx, "the copy", |cx| {
        clipboard(cx).as_deref() == Some(SECRET)
    });
    assert_eq!(on_screen(&view, cx), None, "copying does not show it");
    let notice = view.read_with(cx, |view, _| view.notice.clone());
    assert!(notice.is_some_and(|notice| !notice.text.contains(SECRET)));
    assert!(matches!(
        &heard.borrow()[..],
        [KeyManagerEvent::PasswordCopied { .. }]
    ));
    cx.executor()
        .advance_clock(COPIED_FOR + Duration::from_secs(1));
    cx.run_until_parked();
    assert_ne!(clipboard(cx).as_deref(), Some(SECRET));
}

#[gpui::test]
fn what_was_copied_later_stays_in_the_clipboard(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (_fake, view, _, cx) = page(true, cx);
    press(&view, "key-copy", cx);
    wait_until(cx, "the copy", |cx| {
        clipboard(cx).as_deref() == Some(SECRET)
    });
    cx.write_to_clipboard(ClipboardItem::new_string("something else".to_owned()));
    cx.executor()
        .advance_clock(COPIED_FOR + Duration::from_secs(1));
    cx.run_until_parked();
    assert_eq!(clipboard(cx).as_deref(), Some("something else"));
}

#[gpui::test]
fn without_the_right_to_read_there_is_nothing_to_press(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (_fake, view, _, cx) = page(false, cx);
    let (_, identity) = mine(&view, cx);
    assert!(!view.read_with(cx, |view, _| view.may_show(&identity)));
    view.update(cx, |view, cx| view.toggle_password(&identity, cx));
    cx.run_until_parked();
    assert_eq!(on_screen(&view, cx), None);
}

#[gpui::test]
fn keys_without_a_passphrase_have_nothing_to_show(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (_fake, view, _, cx) = page(true, cx);
    let (_, any) = mine(&view, cx);
    let key = |has_passphrase| Identity {
        kind: IdentityKind::StoredKey {
            public_key: "ssh-ed25519 AAAA me".to_owned(),
            has_passphrase,
        },
        ..any.clone()
    };
    let (plain, protected) = (key(false), key(true));
    view.read_with(cx, |view, _| {
        assert!(!view.may_show(&plain));
        assert!(view.may_show(&protected));
    });
}
