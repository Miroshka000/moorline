//! A locked vault: the pane works on this computer, says why the hosts are missing, and lists
//! them once the vault opens.

use crate::common::NoticeKind;
use crate::sftp::{FilePane, Location};
use crate::test_support::{draw_both_themes, enter_tokio, init, on_tokio, open, wait_until};
use gpui::TestAppContext;
use moorline_api::secret::Secret;
use moorline_testkit::{FAKE_MASTER_PASSWORD, FakeCore, VaultStart};

#[gpui::test]
fn without_hosts_the_pane_says_why_until_the_vault_opens(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    init(cx);
    let fake = FakeCore::builder().vault(VaultStart::Locked).build();
    let core = fake.core.clone();
    let (pane, cx) = open(cx, move |window, cx| {
        FilePane::new(core, "left", Location::Local, window, cx)
    });
    wait_until(cx, "this computer's home and the hosts' error", |cx| {
        pane.read_with(cx, |pane, _| {
            pane.fs.is_some() && !pane.loading && pane.hosts_notice.is_some()
        })
    });
    let notice = pane.read_with(cx, |pane, _| pane.hosts_notice.clone().unwrap());
    assert_eq!(notice.kind, NoticeKind::Error);
    draw_both_themes(cx);

    let vault = fake.core.vault.clone();
    on_tokio(async move {
        let master = Secret::new(FAKE_MASTER_PASSWORD.to_owned());
        vault.unlock(master, false).await
    })
    .unwrap();
    wait_until(cx, "the hosts after the unlock", |cx| {
        pane.read_with(cx, |pane, _| {
            pane.hosts_notice.is_none() && !pane.hosts.is_empty()
        })
    });
}
