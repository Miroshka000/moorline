//! Dragging files with the mouse between two hosts, and dropping files from the system.

use super::{HOME, REPORT, REPORT_TEXT, fake_with_report, open_panel, panes, shows, wait_for_file};
use crate::test_support::{draw, enter_tokio, wait_until};
use gpui::{
    ExternalPaths, FileDropEvent, Modifiers, MouseButton, TestAppContext, VisualTestContext, point,
    px,
};
use moorline_testkit::fixtures::ids;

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

#[gpui::test]
fn dragging_a_file_to_the_other_host_copies_it(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let fake = fake_with_report();
    let (panel, cx) = open_panel(cx, fake.core.clone(), Some(ids::WEB_1), Some(ids::WEB_2));
    drag(cx, "left-row-p10-report.txt", "right-list");
    wait_for_file(cx, &fake, ids::WEB_2, REPORT);
    assert_eq!(
        fake.fs_world.read_file(ids::WEB_2, REPORT).unwrap(),
        REPORT_TEXT
    );
    let [_, right] = panes(cx, &panel);
    wait_until(cx, "the right pane shows the copy", |cx| {
        shows(cx, &right, "p10-report.txt")
    });
}

#[gpui::test]
fn files_and_folders_dropped_from_the_system_go_to_the_host(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("p10-dropped.txt");
    std::fs::write(&file, "from the desktop").unwrap();
    let folder = dir.path().join("p10-drop");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("inside.txt"), "inside").unwrap();
    let fake = fake_with_report();
    let (panel, cx) = open_panel(cx, fake.core.clone(), Some(ids::WEB_1), Some(ids::WEB_2));
    draw(cx);
    let position = cx.debug_bounds("right-list").unwrap().center();
    let paths = ExternalPaths(vec![file, folder].into());
    cx.simulate_event(FileDropEvent::Entered { position, paths });
    cx.simulate_event(FileDropEvent::Pending { position });
    cx.simulate_event(FileDropEvent::Submit { position });
    let dropped = format!("{HOME}/p10-dropped.txt");
    wait_for_file(cx, &fake, ids::WEB_2, &dropped);
    let inside = format!("{HOME}/p10-drop/inside.txt");
    wait_for_file(cx, &fake, ids::WEB_2, &inside);
    assert_eq!(
        fake.fs_world.read_file(ids::WEB_2, &dropped).unwrap(),
        "from the desktop"
    );
    let [_, right] = panes(cx, &panel);
    wait_until(cx, "the pane shows the dropped folder", |cx| {
        shows(cx, &right, "p10-drop")
    });
}
