//! Search in scrollback and screen.

use super::*;

#[gpui::test]
fn search_finds_and_shows_older_matches(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    wait_running(&view, cx);
    let lines: String = (1..=300).map(|n| format!("entry {n}\r\n")).collect();
    shells.print(0, &lines);
    wait_for(cx, "the entries", WAIT, |cx| {
        screen(&view, cx).contains("entry 300")
    });

    cx.dispatch_action(Find);
    settle(cx);
    let input = view.read_with(cx, |view, _| view.search.as_ref().unwrap().input.clone());
    cx.update(|window, cx| input.update(cx, |input, cx| input.set_value("entry 42", window, cx)));
    view.update(cx, |view, cx| view.run_search(cx));
    wait_for(cx, "the search", WAIT, |cx| {
        results_text(&view, cx) == "entry 42"
    });
    let (found, current_row) = view.read_with(cx, |view, _| {
        let search = view.search.as_ref().unwrap();
        let current = search.results.current().unwrap();
        let viewport = Viewport::of(view.model.lock().as_ref());
        (search.results.len(), viewport.row_of(current.start.0))
    });
    assert_eq!(found, 1);
    let rows = view.read_with(cx, |view, _| i64::from(view.model.lock().size().rows));
    assert!(
        (0..rows).contains(&current_row),
        "the match was scrolled into view"
    );
    assert!(screen(&view, cx).contains("entry 42"));
}

fn found(view: &Entity<TerminalView>, cx: &mut VisualTestContext) -> usize {
    view.read_with(cx, |view, _| {
        view.search.as_ref().map_or(0, |s| s.results.len())
    })
}

/// Asking for a search returns at once: the results come from the background, and output
/// while the bar is open searches again.
#[gpui::test]
fn the_search_runs_in_the_background_and_follows_output(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    wait_running(&view, cx);
    shells.print(0, "needle one\r\nhay\r\n");
    wait_for(cx, "the text", WAIT, |cx| screen(&view, cx).contains("hay"));

    cx.dispatch_action(Find);
    settle(cx);
    let input = view.read_with(cx, |view, _| view.search.as_ref().unwrap().input.clone());
    cx.update(|window, cx| input.update(cx, |input, cx| input.set_value("needle", window, cx)));
    view.update(cx, |view, cx| {
        view.run_search(cx);
        let search = view.search.as_ref().unwrap();
        assert_eq!(
            search.results.len(),
            0,
            "nothing is searched on the UI thread"
        );
    });
    wait_for(cx, "the first search", WAIT, |cx| found(&view, cx) == 1);

    shells.print(0, "needle two\r\n");
    wait_for(cx, "the search after output", WAIT, |cx| {
        found(&view, cx) == 2
    });
}
