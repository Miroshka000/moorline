//! Frames stay short over 100k lines of scrollback.

use super::*;

/// 100k lines of scrollback: every frame costs only the visible rows, wherever the view is.
#[gpui::test]
fn scrolling_100k_lines_keeps_frames_short(cx: &mut TestAppContext) {
    const LINES: usize = 100_000;
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    wait_running(&view, cx);
    let mut chunk = String::new();
    for n in 1..=LINES {
        chunk.push_str(&format!(
            "\x1b[3{}mline {n}\x1b[0m of the scroll test\r\n",
            n % 7
        ));
        if n % 2000 == 0 {
            shells.print(0, &std::mem::take(&mut chunk));
        }
    }
    wait_for(cx, "100k lines", WAIT, |cx| {
        view.read_with(cx, |view, _| view.model.lock().scrollback_len()) >= LINES - 100
    });

    let scrollback = view.read_with(cx, |view, _| view.model.lock().scrollback_len());
    let mut slowest = Duration::ZERO;
    let mut total = Duration::ZERO;
    let steps = 200;
    for step in 0..=steps {
        let offset = scrollback * step / steps;
        view.update(cx, |view, cx| {
            view.model.lock().scroll_to(offset);
            cx.notify();
        });
        let started = Instant::now();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let took = started.elapsed();
        slowest = slowest.max(took);
        total += took;
    }
    let average = total / (steps as u32 + 1);
    println!(
        "100k lines: {scrollback} in scrollback, frame average {average:?}, slowest {slowest:?}"
    );
    assert!(
        screen(&view, cx).contains("line 1"),
        "the top of the scrollback is reachable"
    );
    // Generous for debug builds on a loaded machine; release frames are far shorter.
    assert!(
        slowest < Duration::from_millis(250),
        "slowest frame {slowest:?}"
    );
    assert!(
        average < Duration::from_millis(50),
        "average frame {average:?}"
    );
}
