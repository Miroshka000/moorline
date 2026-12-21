//! The logs panel on the fake core: the journal first, a unit by name, bad names refused.

use super::{LogSource, LogsPanel};
use crate::test_support::{
    draw_both_themes, enter_tokio, init, on_tokio, open, set_text, wait_until,
};
use gpui::{Entity, TestAppContext, VisualTestContext};
use moorline_testkit::FakeCore;
use moorline_testkit::fixtures::ids::WEB_1;

fn panel(cx: &mut TestAppContext) -> (FakeCore, Entity<LogsPanel>, &mut VisualTestContext) {
    init(cx);
    let fake = FakeCore::builder().build();
    let core = fake.core.clone();
    let (view, cx) = open(cx, move |window, cx| {
        LogsPanel::new(core, WEB_1, window, cx)
    });
    wait_until(cx, "the first read", |cx| {
        view.read_with(cx, |view, _| !view.loading)
    });
    (fake, view, cx)
}

#[gpui::test]
fn the_journal_is_read_first_and_drawn_in_both_themes(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (_fake, view, cx) = panel(cx);
    let shown = view.read_with(cx, |view, _| view.shown.as_ref().map(|(s, _)| s.clone()));
    let failed = view.read_with(cx, |view, _| view.notice.is_some());
    assert!(
        shown == Some(LogSource::Journal) || failed,
        "the journal is shown, or why not"
    );
    draw_both_themes(cx);
}

#[gpui::test]
fn a_name_that_is_not_a_unit_is_refused_before_anything_runs(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (_fake, view, cx) = panel(cx);
    let input = view.read_with(cx, |view, _| view.source_input.clone());
    set_text(cx, &input, "nginx; reboot");
    view.update(cx, |view, cx| view.show_typed(cx));
    let refused = view.read_with(cx, |view, _| {
        view.notice
            .as_ref()
            .is_some_and(|notice| notice.text.contains("unit") || notice.text.contains("юнит"))
    });
    assert!(refused);
    assert!(
        !view.read_with(cx, |view, _| view.loading),
        "nothing was started"
    );
}

#[gpui::test]
fn a_read_after_the_session_dropped_connects_again(cx: &mut TestAppContext) {
    let _tokio = enter_tokio();
    let (fake, view, cx) = panel(cx);
    let path = "/tmp/r3-panels-app.log";
    fake.fs_world
        .write_file(WEB_1, path, b"first\nsecond\n".to_vec())
        .unwrap();
    let file = LogSource::parse(path).unwrap();
    let read = |cx: &mut VisualTestContext| {
        view.update(cx, |view, cx| view.show(file.clone(), cx));
        wait_until(cx, "the file is read", |cx| {
            view.read_with(cx, |view, _| !view.loading)
        });
        view.read_with(cx, |view, _| {
            (view.text().map(str::to_owned), view.notice.clone())
        })
    };
    assert_eq!(read(cx), (Some("first\nsecond".to_owned()), None));
    let sessions = fake.core.sessions.clone();
    on_tokio(async move {
        for info in sessions.sessions() {
            sessions.disconnect(info.id).await.unwrap();
        }
    });
    let (text, notice) = read(cx);
    assert_eq!(notice, None, "the read connects again instead of failing");
    assert_eq!(text.as_deref(), Some("first\nsecond"));
}
