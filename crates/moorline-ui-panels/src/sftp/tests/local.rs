//! The pane on this computer, copies both ways through the transfer engine, and switching a
//! pane to another host from its dropdown.

use super::{REPORT_TEXT, fake_with_report, go_to, open_panel, panes, shows, wait_for_file};
use crate::sftp::Location;
use crate::test_support::{click, draw_both_themes, enter_tokio, wait_until};
use gpui::TestAppContext;
use moorline_testkit::fixtures::ids;

#[gpui::test]
fn files_copy_between_this_computer_and_a_host_both_ways(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("p10-local.txt"), "from this computer").unwrap();
    let fake = fake_with_report();
    let (panel, cx) = open_panel(cx, fake.core.clone(), None, Some(ids::WEB_1));
    let [left, right] = panes(cx, &panel);
    assert_eq!(left.read_with(cx, |pane, _| pane.location), Location::Local);
    go_to(cx, &left, &dir.path().to_string_lossy());
    wait_until(cx, "the temporary folder", |cx| {
        shows(cx, &left, "p10-local.txt")
    });
    draw_both_themes(cx);

    click(cx, "left-row-p10-local.txt");
    cx.simulate_keystrokes("f5");
    let uploaded = "/home/deploy/p10-local.txt";
    wait_for_file(cx, &fake, ids::WEB_1, uploaded);
    assert_eq!(
        fake.fs_world.read_file(ids::WEB_1, uploaded).unwrap(),
        "from this computer"
    );
    wait_until(cx, "the host's pane shows the upload", |cx| {
        shows(cx, &right, "p10-local.txt")
    });

    click(cx, "right-row-p10-report.txt");
    cx.simulate_keystrokes("f5");
    let downloaded = dir.path().join("p10-report.txt");
    wait_until(cx, "the download", |_| {
        std::fs::read_to_string(&downloaded).is_ok_and(|text| text == REPORT_TEXT)
    });
    wait_until(cx, "this computer's pane shows it", |cx| {
        shows(cx, &left, "p10-report.txt")
    });
}

#[gpui::test]
fn a_pane_switches_to_the_host_chosen_in_its_dropdown(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let fake = fake_with_report();
    let (panel, cx) = open_panel(cx, fake.core.clone(), Some(ids::WEB_1), Some(ids::WEB_2));
    let [_, right] = panes(cx, &panel);
    wait_until(cx, "the hosts in the dropdown", |cx| {
        right.read_with(cx, |pane, _| !pane.hosts.is_empty())
    });
    click(cx, "right-location");
    cx.simulate_input("db-1");
    cx.simulate_keystrokes("enter");
    wait_until(cx, "db-1's home folder", |cx| {
        right.read_with(cx, |pane, _| {
            pane.location == Location::Remote(ids::DB_1) && pane.path == "/home/admin"
        })
    });
    assert!(right.read_with(cx, |pane, _| pane.notice.is_none()));
}
