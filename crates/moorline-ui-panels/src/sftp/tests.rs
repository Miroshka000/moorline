//! The SFTP panel on the fake core: listing, drag and drop between two fake hosts, F5, conflicts,
//! folders.

use super::SftpPanel;
use crate::actions::{CopyToOtherPane, NewFolder};
use crate::test_support::{draw, draw_both_themes, enter_tokio, init, open, wait_until};
use gpui::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px};
use moorline_testkit::FakeCore;
use moorline_testkit::fixtures::ids;

const HOME: &str = "/home/deploy";
const REPORT: &str = "/home/deploy/p10-report.txt";

/// `web-1` and `web-2` side by side; `web-1` has a report, `web-2` an older one if `clash`.
fn panel_on_two_hosts(
    cx: &mut TestAppContext,
    clash: bool,
) -> (FakeCore, Entity<SftpPanel>, &mut VisualTestContext) {
    init(cx);
    let fake = FakeCore::builder().build();
    fake.fs_world
        .write_file(ids::WEB_1, REPORT, "quarterly numbers")
        .unwrap();
    if clash {
        fake.fs_world
            .write_file(ids::WEB_2, REPORT, "old numbers")
            .unwrap();
    }
    let core = fake.core.clone();
    let (panel, cx) = open(cx, move |window, cx| {
        SftpPanel::new(core, Some(ids::WEB_1), Some(ids::WEB_2), window, cx)
    });
    wait_until(cx, "both panes list the home folders", |cx| {
        panel.read_with(cx, |panel, cx| {
            [&panel.left, &panel.right].into_iter().all(|pane| {
                let pane = pane.read(cx);
                pane.path == HOME && !pane.entries.is_empty()
            })
        })
    });
    (fake, panel, cx)
}

fn drag(cx: &mut VisualTestContext, from: &'static str, to: &'static str) {
    draw(cx);
    let start = cx.debug_bounds(from).expect(from).center();
    let target = cx.debug_bounds(to).expect(to);
    let end = target.bottom_left() + point(px(30.), px(-8.));
    let none = Modifiers::none();
    cx.simulate_mouse_down(start, MouseButton::Left, none);
    cx.simulate_mouse_move(
        start + point(px(12.), px(4.)),
        Some(MouseButton::Left),
        none,
    );
    cx.simulate_mouse_move(end, Some(MouseButton::Left), none);
    cx.simulate_mouse_up(end, MouseButton::Left, none);
}

fn wait_for_file(
    cx: &mut VisualTestContext,
    fake: &FakeCore,
    host: moorline_api::ids::HostId,
    path: &str,
) {
    wait_until(cx, path, |_| fake.fs_world.read_file(host, path).is_some());
}

#[gpui::test]
fn dragging_a_file_to_the_other_host_copies_it(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (fake, panel, cx) = panel_on_two_hosts(cx, false);
    drag(cx, "left-row-p10-report.txt", "right-list");
    wait_for_file(cx, &fake, ids::WEB_2, REPORT);
    assert_eq!(
        fake.fs_world.read_file(ids::WEB_2, REPORT).unwrap(),
        "quarterly numbers"
    );
    wait_until(cx, "the right pane shows the copy", |cx| {
        panel.read_with(cx, |panel, cx| {
            panel
                .right
                .read(cx)
                .entries
                .iter()
                .any(|e| e.name == "p10-report.txt")
        })
    });
}

#[gpui::test]
fn f5_copies_the_selection_and_names_that_exist_ask_first(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (fake, panel, cx) = panel_on_two_hosts(cx, true);
    draw(cx);
    let row = cx.debug_bounds("left-row-p10-report.txt").unwrap().center();
    cx.simulate_click(row, Modifiers::none());
    cx.dispatch_action(CopyToOtherPane);
    wait_until(cx, "the conflict question", |cx| {
        panel.read_with(cx, |panel, _| panel.pending.is_some())
    });
    let conflicts = panel.read_with(cx, |panel, _| panel.pending.clone().unwrap().conflicts);
    assert_eq!(conflicts, ["p10-report.txt"]);
    draw_both_themes(cx);
    panel.update_in(cx, |panel, window, cx| {
        panel.resolve_pending(
            Some(moorline_api::sftp::ConflictPolicy::Overwrite),
            window,
            cx,
        )
    });
    wait_until(cx, "the copy replaced the old file", |_| {
        fake.fs_world.read_file(ids::WEB_2, REPORT).as_deref()
            == Some(b"quarterly numbers".as_slice())
    });
}

#[gpui::test]
fn a_new_folder_is_created_renamed_and_deleted_from_the_keyboard(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (_fake, panel, cx) = panel_on_two_hosts(cx, false);
    let left = panel.read_with(cx, |panel, _| panel.left.clone());
    let focus = left.read_with(cx, |pane, _| pane.focus.clone());
    cx.update(|window, cx| window.focus(&focus, cx));
    cx.dispatch_action(NewFolder);
    draw_both_themes(cx);
    cx.simulate_input("p10-folder");
    cx.simulate_keystrokes("enter");
    let shown = |cx: &mut VisualTestContext, name: &str| {
        left.read_with(cx, |pane, _| pane.entries.iter().any(|e| e.name == name))
    };
    wait_until(cx, "the pane shows it", |cx| shown(cx, "p10-folder"));
    let index = left.read_with(cx, |pane, _| {
        (0..pane.visible.len())
            .find(|i| pane.entry(*i).is_some_and(|e| e.name == "p10-folder"))
            .unwrap()
    });
    left.update(cx, |pane, cx| {
        pane.selection.click(index, false, false);
        cx.notify();
    });
    cx.simulate_keystrokes("f2");
    cx.simulate_keystrokes("ctrl-a");
    cx.simulate_input("p10-renamed");
    cx.simulate_keystrokes("enter");
    wait_until(cx, "the rename", |cx| {
        shown(cx, "p10-renamed") && !shown(cx, "p10-folder")
    });
    let index = left.read_with(cx, |pane, _| {
        (0..pane.visible.len())
            .find(|i| pane.entry(*i).is_some_and(|e| e.name == "p10-renamed"))
            .unwrap()
    });
    left.update(cx, |pane, cx| {
        pane.selection.click(index, false, false);
        cx.notify();
    });
    let focus = left.read_with(cx, |pane, _| pane.focus.clone());
    cx.update(|window, cx| window.focus(&focus, cx));
    cx.simulate_keystrokes("delete");
    assert!(left.read_with(cx, |pane, _| pane.confirm_delete.is_some()));
    left.update_in(cx, |pane, window, cx| pane.delete_confirmed(window, cx));
    wait_until(cx, "the delete", |cx| !shown(cx, "p10-renamed"));
}
