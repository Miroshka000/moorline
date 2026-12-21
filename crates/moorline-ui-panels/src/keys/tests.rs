//! The key manager on the fake core: generate, import, copy, delete.

use super::KeyManager;
use super::view::KeyForm;
use crate::actions::NewItem;
use crate::test_support::{
    click, draw_both_themes, enter_tokio, init, on_tokio, open, set_text, wait_until,
};
use gpui::{Entity, TestAppContext, VisualTestContext};
use moorline_api::model::IdentityKind;
use moorline_testkit::FakeCore;
use moorline_testkit::fixtures::ids;
use std::path::PathBuf;

fn manager(cx: &mut TestAppContext) -> (FakeCore, Entity<KeyManager>, &mut VisualTestContext) {
    manager_with_keys_of(None, cx)
}

fn manager_with_keys_of(
    keys_dir: Option<PathBuf>,
    cx: &mut TestAppContext,
) -> (FakeCore, Entity<KeyManager>, &mut VisualTestContext) {
    init(cx);
    let fake = FakeCore::builder().build();
    let core = fake.core.clone();
    let (view, cx) = open(cx, move |window, cx| {
        KeyManager::new(core, keys_dir, None, window, cx)
    });
    wait_until(cx, "the demo identities", |cx| {
        view.read_with(cx, |view, _| view.identities.len() == 3)
    });
    (fake, view, cx)
}

fn identity_count(cx: &mut VisualTestContext, view: &Entity<KeyManager>) -> usize {
    view.read_with(cx, |view, _| view.identities.len())
}

#[gpui::test]
fn ctrl_n_generates_a_key_and_shows_its_public_half(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (_fake, view, cx) = manager(cx);
    let focus = view.read_with(cx, |view, _| view.focus.clone());
    cx.update(|window, cx| window.focus(&focus, cx));
    cx.dispatch_action(NewItem);
    assert_eq!(view.read_with(cx, |view, _| view.form), KeyForm::Generate);
    cx.simulate_input("laptop");
    cx.simulate_keystrokes("enter");
    wait_until(cx, "the new key", |cx| identity_count(cx, &view) == 4);
    let generated = view
        .read_with(cx, |view, _| view.generated.clone())
        .unwrap();
    assert!(generated.1.starts_with("ssh-ed25519 "), "{}", generated.1);
    draw_both_themes(cx);
    assert!(view.read_with(cx, |view, _| {
        view.identities.iter().any(|i| i.label == "laptop")
    }));
}

#[gpui::test]
fn a_key_file_is_imported_and_its_public_key_copied(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (_fake, view, cx) = manager(cx);
    let key = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testenv/keys/id_ed25519");
    view.update_in(cx, |view, window, cx| {
        view.open_form(KeyForm::Import, window, cx)
    });
    let (path, label) = view.read_with(cx, |view, _| {
        (view.path_input.clone(), view.label_input.clone())
    });
    set_text(cx, &path, &key.to_string_lossy());
    set_text(cx, &label, "testenv");
    draw_both_themes(cx);
    view.update_in(cx, |view, window, cx| view.import(window, cx));
    wait_until(cx, "the imported key", |cx| identity_count(cx, &view) == 4);
    let imported = view.read_with(cx, |view, _| {
        view.identities
            .iter()
            .find(|i| i.label == "testenv")
            .cloned()
            .unwrap()
    });
    assert!(
        matches!(&imported.kind, IdentityKind::StoredKey { public_key, has_passphrase: false }
        if public_key.ends_with("tester@moorline-testenv"))
    );
    view.update(cx, |view, cx| view.copy_public_key(&imported, cx));
    let copied = cx
        .read_from_clipboard()
        .and_then(|item| item.text())
        .unwrap();
    assert!(copied.starts_with("ssh-ed25519 AAAAC3"), "{copied}");
}

/// Two keys of the testenv, one with a passphrase, in a folder of their own.
fn a_folder_with_two_keys() -> tempfile::TempDir {
    let testenv = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testenv/keys");
    let dir = tempfile::tempdir().unwrap();
    for name in ["id_ed25519", "id_ed25519_passphrase"] {
        std::fs::copy(testenv.join(name), dir.path().join(name)).unwrap();
    }
    dir
}

#[gpui::test]
fn keys_of_the_ssh_folder_are_offered_until_the_vault_has_them(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let dir = a_folder_with_two_keys();
    let (fake, view, cx) = manager_with_keys_of(Some(dir.path().to_owned()), cx);
    wait_until(cx, "the keys of the folder", |cx| {
        view.read_with(cx, |view, _| view.found.len() == 2)
    });
    draw_both_themes(cx);
    assert_eq!(
        identity_count(cx, &view),
        3,
        "nothing is taken without a click"
    );
    click(cx, "found-add-0");
    wait_until(cx, "the first key", |cx| identity_count(cx, &view) == 4);
    // One is left: its own button is enough, "add all" is gone.
    draw_both_themes(cx);
    assert!(cx.debug_bounds("found-add-all").is_none());
    click(cx, "found-add-0");
    wait_until(cx, "the second key", |cx| identity_count(cx, &view) == 5);
    draw_both_themes(cx);
    assert!(
        cx.debug_bounds("found-add-0").is_none(),
        "the vault has both"
    );
    let identities = fake.core.identities.clone();
    let stored = on_tokio(async move { identities.identities().await }).unwrap();
    let locked = stored.iter().find(|i| i.label == "id_ed25519_passphrase");
    assert!(
        matches!(
            locked.map(|identity| &identity.kind),
            Some(IdentityKind::StoredKey {
                has_passphrase: true,
                ..
            })
        ),
        "the passphrase is asked on connect"
    );
}

#[gpui::test]
fn every_key_of_the_ssh_folder_goes_in_with_one_click(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let dir = a_folder_with_two_keys();
    let (_fake, view, cx) = manager_with_keys_of(Some(dir.path().to_owned()), cx);
    wait_until(cx, "the keys of the folder", |cx| {
        view.read_with(cx, |view, _| view.found.len() == 2)
    });
    click(cx, "found-add-all");
    wait_until(cx, "both keys", |cx| identity_count(cx, &view) == 5);
    assert!(view.read_with(cx, |view, _| view.notice.is_some() && !view.busy));
}

#[gpui::test]
fn a_bad_file_is_refused_with_a_reason(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (_fake, view, cx) = manager(cx);
    let pub_file =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testenv/keys/id_ed25519.pub");
    view.update_in(cx, |view, window, cx| {
        view.open_form(KeyForm::Import, window, cx)
    });
    let path = view.read_with(cx, |view, _| view.path_input.clone());
    set_text(cx, &path, &pub_file.to_string_lossy());
    view.update_in(cx, |view, window, cx| view.import(window, cx));
    wait_until(cx, "the refusal", |cx| {
        view.read_with(cx, |view, _| view.notice.is_some() && !view.busy)
    });
    assert_eq!(identity_count(cx, &view), 3);
}

#[gpui::test]
fn deleting_asks_first_and_shows_where_a_key_is_used(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (_fake, view, cx) = manager(cx);
    let used = view.read_with(cx, |view, _| view.used_by(ids::DEPLOY_KEY).len());
    assert_eq!(
        used, 4,
        "web-1, web-2, staging and backup log in with the deploy key"
    );
    let (index, list_focus) = view.read_with(cx, |view, _| {
        let index = view
            .identities
            .iter()
            .position(|i| i.id == ids::AGENT_KEY)
            .unwrap();
        (index, view.list_focus.clone())
    });
    view.update(cx, |view, _| view.cursor = Some(index));
    cx.update(|window, cx| window.focus(&list_focus, cx));
    cx.simulate_keystrokes("delete");
    assert_eq!(
        view.read_with(cx, |view, _| view.confirm_delete),
        Some(ids::AGENT_KEY)
    );
    assert_eq!(
        identity_count(cx, &view),
        3,
        "nothing is deleted before the answer"
    );
    view.update(cx, |view, cx| view.delete(ids::AGENT_KEY, cx));
    wait_until(cx, "the delete", |cx| identity_count(cx, &view) == 2);
    assert!(view.read_with(cx, |view, _| {
        view.identities.iter().all(|i| i.id != ids::AGENT_KEY)
    }));
}
