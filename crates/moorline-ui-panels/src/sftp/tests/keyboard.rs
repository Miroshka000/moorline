//! The file-manager keys: F5 with the "already there" question, F7, F2 and Delete, and the
//! errors of a failed change, which stay on show after the folder reloads.

use super::{HOME, REPORT, REPORT_TEXT, fake_with_report, open_panel, panes, shows};
use crate::common::{Notice, NoticeKind};
use crate::sftp::FilePane;
use crate::test_support::{click, draw_both_themes, enter_tokio, on_tokio, primary, wait_until};
use gpui::{Entity, TestAppContext, VisualTestContext};
use moorline_api::core::Core;
use moorline_api::ssh::ConnectOptions;
use moorline_testkit::fixtures::ids;

#[gpui::test]
fn f5_copies_the_selection_and_names_that_exist_ask_first(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let fake = fake_with_report();
    fake.fs_world
        .write_file(ids::WEB_2, REPORT, "old numbers")
        .unwrap();
    let (panel, cx) = open_panel(cx, fake.core.clone(), Some(ids::WEB_1), Some(ids::WEB_2));
    click(cx, "left-row-p10-report.txt");
    cx.simulate_keystrokes("f5");
    wait_until(cx, "the conflict question", |cx| {
        panel.read_with(cx, |panel, _| panel.pending.is_some())
    });
    let conflicts = panel.read_with(cx, |panel, _| panel.pending.clone().unwrap().conflicts);
    assert_eq!(conflicts, ["p10-report.txt"]);
    draw_both_themes(cx);
    click(cx, "conflict-replace");
    wait_until(cx, "the copy replaced the old file", |_| {
        fake.fs_world.read_file(ids::WEB_2, REPORT).as_deref() == Some(REPORT_TEXT.as_bytes())
    });
}

#[gpui::test]
fn a_new_folder_is_created_renamed_and_deleted_from_the_keyboard(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let fake = fake_with_report();
    let (panel, cx) = open_panel(cx, fake.core.clone(), Some(ids::WEB_1), Some(ids::WEB_2));
    let [left, _] = panes(cx, &panel);
    click(cx, "left-row-p10-report.txt");
    cx.simulate_keystrokes("f7");
    draw_both_themes(cx);
    cx.simulate_input("p10-folder");
    cx.simulate_keystrokes("enter");
    wait_until(cx, "the new folder", |cx| shows(cx, &left, "p10-folder"));
    click(cx, "left-row-p10-folder");
    cx.simulate_keystrokes("f2");
    cx.simulate_keystrokes(&primary("a"));
    cx.simulate_input("p10-renamed");
    cx.simulate_keystrokes("enter");
    wait_until(cx, "the rename", |cx| {
        shows(cx, &left, "p10-renamed") && !shows(cx, &left, "p10-folder")
    });
    click(cx, "left-row-p10-renamed");
    cx.simulate_keystrokes("delete");
    draw_both_themes(cx);
    click(cx, "left-delete-yes");
    wait_until(cx, "the delete", |cx| !shows(cx, &left, "p10-renamed"));
}

#[gpui::test]
fn the_error_of_a_failed_change_stays_after_the_reload(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let fake = fake_with_report();
    for (path, text) in [("p10-taken", "a file"), ("p10-full/inside.txt", "x")] {
        let path = format!("{HOME}/{path}");
        fake.fs_world.write_file(ids::WEB_1, &path, text).unwrap();
    }
    let (panel, cx) = open_panel(cx, fake.core.clone(), Some(ids::WEB_1), Some(ids::WEB_2));
    let [left, _] = panes(cx, &panel);

    click(cx, "left-row-p10-report.txt");
    cx.simulate_keystrokes("f7");
    cx.simulate_input("p10-taken");
    let before = generation(cx, &left);
    cx.simulate_keystrokes("enter");
    expect_error_after_reload(cx, &left, before, "a folder over a file");

    click(cx, "left-row-p10-taken");
    cx.simulate_keystrokes("f2");
    cx.simulate_keystrokes(&primary("a"));
    cx.simulate_input("p10-full");
    let before = generation(cx, &left);
    cx.simulate_keystrokes("enter");
    expect_error_after_reload(cx, &left, before, "a rename onto a full folder");

    click(cx, "left-row-p10-taken");
    remove_behind_the_panel(fake.core.clone(), format!("{HOME}/p10-taken"));
    cx.simulate_keystrokes("delete");
    let before = generation(cx, &left);
    click(cx, "left-delete-yes");
    expect_error_after_reload(cx, &left, before, "deleting a file that is gone");
    assert!(
        !shows(cx, &left, "p10-taken"),
        "the reload shows it is gone"
    );
}

fn generation(cx: &mut VisualTestContext, pane: &Entity<FilePane>) -> u64 {
    pane.read_with(cx, |pane, _| pane.generation)
}

/// Waits for the reload that follows a change, then checks the change's error is still shown.
fn expect_error_after_reload(
    cx: &mut VisualTestContext,
    pane: &Entity<FilePane>,
    before: u64,
    what: &str,
) {
    wait_until(cx, what, |cx| {
        pane.read_with(cx, |pane, _| pane.generation > before && !pane.loading)
    });
    cx.run_until_parked();
    let notice = pane.read_with(cx, |pane, _| pane.notice.clone());
    assert!(
        matches!(
            notice,
            Some(Notice {
                kind: NoticeKind::Error,
                ..
            })
        ),
        "{what}: {notice:?}"
    );
}

/// Someone else removes `path` on `web-1` while the pane still lists it.
fn remove_behind_the_panel(core: Core, path: String) {
    on_tokio(async move {
        let options = ConnectOptions {
            reuse: true,
            ..ConnectOptions::default()
        };
        let lease = core.sessions.connect(ids::WEB_1, options).await?;
        let fs = core.fs.fs(lease.id).await?;
        fs.remove(&path, false).await
    })
    .unwrap();
}
