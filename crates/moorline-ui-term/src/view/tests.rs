//! The view in a gpui test window on fakes: shell I/O, keys, IME, paste, clipboard, links, TUI
//! buttons, notifications, mouse, file drops, search, shell exit and reconnect, scrolling 100k
//! lines.

use super::{Prompt, ShellState, TerminalEvent, TerminalSource, TerminalView};
use crate::actions::{ConfirmPrompt, Copy, Find, Paste};
use async_trait::async_trait;
use bytes::Bytes;
use gpui::{
    ClipboardItem, Entity, EntityInputHandler, ExternalPaths, Focusable, Modifiers, MouseButton,
    Pixels, Point, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, point, px, size,
};
use moorline_api::core::Core;
use moorline_api::ids::ShellId;
use moorline_api::ssh::{PtyRequest, ShellHandle, ShellInput};
use moorline_api::term::LocalShellSpawner;
use moorline_api::{KError, KResult};
use moorline_testkit::fixtures::ids::WEB_1;
use moorline_testkit::{FakeCore, FakeTerminalFactory, fake_core};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, oneshot};

/// The far end of a shell the view started.
struct ShellEnd {
    pty: PtyRequest,
    input: mpsc::Receiver<ShellInput>,
    received: Vec<ShellInput>,
    output: mpsc::Sender<Bytes>,
    exit: Option<oneshot::Sender<Option<i32>>>,
}

/// Local shells whose other end the test holds.
#[derive(Clone, Default)]
struct ProbeShells {
    ends: Arc<Mutex<Vec<ShellEnd>>>,
}

#[async_trait]
impl LocalShellSpawner for ProbeShells {
    async fn spawn(
        &self,
        pty: PtyRequest,
        _program: Option<String>,
        _cwd: Option<String>,
    ) -> KResult<ShellHandle> {
        let (input, input_rx) = mpsc::channel(1024);
        let (output_tx, output) = mpsc::channel(1024);
        let (exit_tx, exit) = oneshot::channel();
        self.ends.lock().unwrap().push(ShellEnd {
            pty,
            input: input_rx,
            received: Vec::new(),
            output: output_tx,
            exit: Some(exit_tx),
        });
        Ok(ShellHandle {
            id: ShellId::new(),
            session: None,
            input,
            output,
            exit,
        })
    }
}

impl ProbeShells {
    fn count(&self) -> usize {
        self.ends.lock().unwrap().len()
    }

    fn print(&self, shell: usize, text: &str) {
        let output = self.ends.lock().unwrap()[shell].output.clone();
        output.try_send(Bytes::from(text.to_owned())).unwrap();
    }

    fn exit(&self, shell: usize, code: Option<i32>) {
        let mut ends = self.ends.lock().unwrap();
        let end = &mut ends[shell];
        end.exit.take().unwrap().send(code).unwrap();
        let (closed, _) = mpsc::channel(1);
        end.output = closed;
    }

    fn pty(&self, shell: usize) -> PtyRequest {
        self.ends.lock().unwrap()[shell].pty.clone()
    }

    /// Everything the view wrote to `shell` so far: data bytes and resizes.
    fn received(&self, shell: usize) -> (Vec<u8>, Vec<(u16, u16)>) {
        let mut ends = self.ends.lock().unwrap();
        let end = &mut ends[shell];
        while let Ok(item) = end.input.try_recv() {
            end.received.push(item);
        }
        let mut data = Vec::new();
        let mut resizes = Vec::new();
        for item in &end.received {
            match item {
                ShellInput::Data(bytes) => data.extend_from_slice(bytes),
                ShellInput::Resize { cols, rows, .. } => resizes.push((*cols, *rows)),
                ShellInput::Eof => {}
            }
        }
        (data, resizes)
    }

    fn typed(&self, shell: usize) -> String {
        String::from_utf8_lossy(&self.received(shell).0).into_owned()
    }
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap()
}

/// A core whose local shells are probes and whose terminals start blank.
fn probe_core(shells: &ProbeShells) -> Core {
    Core {
        local_shells: Arc::new(shells.clone()),
        terminals: Arc::new(FakeTerminalFactory::blank()),
        ..fake_core()
    }
}

fn open(
    cx: &mut TestAppContext,
    core: Core,
    source: TerminalSource,
) -> (Entity<TerminalView>, &mut VisualTestContext) {
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_component::init(cx);
        crate::init(cx);
    });
    let (view, cx) = cx.add_window_view(|window, cx| TerminalView::new(core, source, window, cx));
    let handle = view.clone();
    cx.update(|window, cx| {
        window.activate_window();
        window.focus(&handle.focus_handle(cx), cx);
    });
    (view, cx)
}

/// Lets timers, tasks and the tokio side move on, then draws a frame.
fn settle(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(Duration::from_millis(20));
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn wait_for(
    cx: &mut VisualTestContext,
    what: &str,
    mut done: impl FnMut(&mut VisualTestContext) -> bool,
) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        settle(cx);
        if done(cx) {
            return;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn wait_running(view: &Entity<TerminalView>, cx: &mut VisualTestContext) {
    wait_for(cx, "a running shell", |cx| {
        view.read_with(cx, |view, _| view.state().is_running())
    });
}

fn screen(view: &Entity<TerminalView>, cx: &mut VisualTestContext) -> String {
    view.read_with(cx, |view, _| view.screen_text())
}

/// Centre of cell `(row, col)` in window coordinates.
fn cell(
    view: &Entity<TerminalView>,
    cx: &mut VisualTestContext,
    row: i64,
    col: u16,
) -> Point<Pixels> {
    view.read_with(cx, |view, _| {
        view.draw
            .geometry
            .unwrap()
            .cells_bounds(row, col, 1)
            .center()
    })
}

fn events(
    view: &Entity<TerminalView>,
    cx: &mut VisualTestContext,
) -> Rc<RefCell<Vec<TerminalEvent>>> {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let sink = seen.clone();
    cx.update(|_, cx| {
        cx.subscribe(view, move |_, event: &TerminalEvent, _| {
            sink.borrow_mut().push(event.clone());
        })
        .detach();
    });
    seen
}

fn link_modifiers() -> Modifiers {
    Modifiers {
        control: !cfg!(target_os = "macos"),
        platform: cfg!(target_os = "macos"),
        ..Modifiers::default()
    }
}

#[gpui::test]
fn typing_and_keys_reach_the_shell(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    wait_running(&view, cx);

    cx.simulate_input("ls -la");
    cx.simulate_keystrokes("enter up ctrl-c tab");
    settle(cx);
    assert_eq!(shells.typed(0), "ls -la\r\x1b[A\x03\t");

    let pty = shells.pty(0);
    assert_eq!(pty.term, "xterm-256color");
    assert!(pty.cols > 0 && pty.rows > 0);
}

#[gpui::test]
fn output_is_shown_and_reported(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    let seen_events = events(&view, cx);
    wait_running(&view, cx);

    shells.print(
        0,
        "hello world\r\n\x1b]0;build: main\x07\x1b]7;file://web-1/srv/my%20app\x07\x07\x1b]133;D;3\x07",
    );
    wait_for(cx, "the output", |cx| {
        screen(&view, cx).contains("hello world")
    });
    view.read_with(cx, |view, _| {
        assert_eq!(view.title(), "build: main");
        assert_eq!(view.working_directory(), Some("/srv/my app"));
    });
    let seen = seen_events.borrow();
    assert!(seen.contains(&TerminalEvent::TitleChanged("build: main".to_owned())));
    assert!(seen.contains(&TerminalEvent::WorkingDirectoryChanged(
        "/srv/my app".to_owned()
    )));
    assert!(seen.contains(&TerminalEvent::Bell));
    assert!(seen.contains(&TerminalEvent::CommandFinished { exit_code: Some(3) }));
    drop(seen);

    // `Running` may come before the subscription (the shell starts on its own thread); the end
    // comes after it.
    shells.exit(0, Some(0));
    wait_for(cx, "the end of the shell", |cx| {
        view.read_with(cx, |view, _| !view.state().is_running())
    });
    let ended = TerminalEvent::StateChanged(ShellState::Exited { code: Some(0) });
    assert!(seen_events.borrow().contains(&ended));
}

#[gpui::test]
fn remote_titles_are_cleaned_and_bells_coalesce(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    let seen = events(&view, cx);
    wait_running(&view, cx);

    shells.print(0, "\x1b]2;invoice\u{202e}fdp.exe\x07\x07\x07\x07\x07ok\r\n");
    wait_for(cx, "the output", |cx| screen(&view, cx).contains("ok"));
    assert_eq!(
        view.read_with(cx, |view, _| view.title().to_owned()),
        "invoicefdp.exe"
    );
    let bells = seen
        .borrow()
        .iter()
        .filter(|event| **event == TerminalEvent::Bell)
        .count();
    assert_eq!(bells, 1, "a burst of BEL rings once");
}

#[gpui::test]
fn the_shell_follows_the_window_size(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    wait_running(&view, cx);

    cx.simulate_resize(size(px(520.), px(330.)));
    settle(cx);
    let grid = view.read_with(cx, |view, _| view.draw.geometry.unwrap());
    let (_, resizes) = shells.received(0);
    assert_eq!(resizes.last(), Some(&(grid.cols, grid.rows)));
    let model_size = view.read_with(cx, |view, _| view.model.lock().size());
    assert_eq!((model_size.cols, model_size.rows), (grid.cols, grid.rows));
}

#[gpui::test]
fn multi_line_paste_asks_unless_the_shell_brackets_it(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    wait_running(&view, cx);

    cx.write_to_clipboard(ClipboardItem::new_string("echo a\necho b\n".to_owned()));
    cx.dispatch_action(Paste);
    settle(cx);
    assert_eq!(shells.typed(0), "", "nothing runs before the answer");
    assert!(view.read_with(cx, |view, _| matches!(view.prompt, Some(Prompt::Paste(_)))));
    cx.dispatch_action(ConfirmPrompt);
    settle(cx);
    assert_eq!(shells.typed(0), "echo a\recho b\r");

    shells.print(0, "\x1b[?2004h");
    settle(cx);
    cx.write_to_clipboard(ClipboardItem::new_string("one\ntwo".to_owned()));
    cx.dispatch_action(Paste);
    settle(cx);
    assert!(view.read_with(cx, |view, _| view.prompt.is_none()));
    assert!(shells.typed(0).ends_with("\x1b[200~one\rtwo\x1b[201~"));

    cx.write_to_clipboard(ClipboardItem::new_string(
        "x\u{1b}[201~; rm -rf ~".to_owned(),
    ));
    cx.dispatch_action(Paste);
    settle(cx);
    assert!(
        shells
            .typed(0)
            .ends_with("\x1b[200~x[201~; rm -rf ~\x1b[201~"),
        "an ESC in the clipboard cannot end the bracket early"
    );
}

#[gpui::test]
fn clipboard_writes_wait_for_the_user(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    wait_running(&view, cx);
    cx.write_to_clipboard(ClipboardItem::new_string("before".to_owned()));

    // "hello", base64.
    shells.print(0, "\x1b]52;c;aGVsbG8=\x07");
    wait_for(cx, "the clipboard question", |cx| {
        view.read_with(cx, |view, _| {
            matches!(view.prompt, Some(Prompt::Clipboard { .. }))
        })
    });
    assert_eq!(
        cx.read_from_clipboard().and_then(|i| i.text()).as_deref(),
        Some("before")
    );
    cx.simulate_keystrokes("enter");
    settle(cx);
    assert_eq!(
        cx.read_from_clipboard().and_then(|i| i.text()).as_deref(),
        Some("before"),
        "Enter typed into the shell does not answer the remote's question"
    );
    cx.dispatch_action(ConfirmPrompt);
    settle(cx);
    assert_eq!(
        cx.read_from_clipboard().and_then(|i| i.text()).as_deref(),
        Some("hello")
    );

    // The remote cannot push aside a question the user is answering.
    cx.write_to_clipboard(ClipboardItem::new_string("echo 1\necho 2".to_owned()));
    cx.dispatch_action(Paste);
    settle(cx);
    shells.print(0, "\x1b]52;c;ZXZpbA==\x07");
    settle(cx);
    assert!(view.read_with(cx, |view, _| matches!(view.prompt, Some(Prompt::Paste(_)))));
    cx.dispatch_action(ConfirmPrompt);
    settle(cx);
    assert!(view.read_with(cx, |view, _| view.prompt.is_none()));
    assert!(shells.typed(0).ends_with("echo 1\recho 2"));

    // A question nobody answers expires.
    cx.write_to_clipboard(ClipboardItem::new_string("kept".to_owned()));
    shells.print(0, "\x1b]52;c;d29ybGQ=\x07");
    wait_for(cx, "the second question", |cx| {
        view.read_with(cx, |view, _| view.prompt.is_some())
    });
    cx.executor().advance_clock(Duration::from_secs(31));
    settle(cx);
    assert!(view.read_with(cx, |view, _| view.prompt.is_none()));
    assert_eq!(
        cx.read_from_clipboard().and_then(|i| i.text()).as_deref(),
        Some("kept")
    );
}

#[gpui::test]
fn links_open_only_after_the_url_was_shown(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    wait_running(&view, cx);
    shells.print(
        0,
        "\x1b]8;;https://example.com/hidden\x1b\\click me\x1b]8;;\x1b\\\r\n\
         see https://example.com/plain now\r\n\
         \x1b]8;;file:///etc/passwd\x1b\\local\x1b]8;;\x1b\\\r\n",
    );
    wait_for(cx, "the links", |cx| screen(&view, cx).contains("local"));

    // OSC 8: the target is hidden, so the click only shows it.
    let hidden = cell(&view, cx, 0, 2);
    cx.simulate_mouse_move(hidden, None, link_modifiers());
    assert!(view.read_with(cx, |view, _| view.pointer.hovered_link.is_some()));
    cx.simulate_click(hidden, link_modifiers());
    assert_eq!(cx.opened_url(), None);
    assert!(view.read_with(cx, |view, _| matches!(view.prompt, Some(Prompt::Link(_)))));
    cx.dispatch_action(ConfirmPrompt);
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://example.com/hidden")
    );

    // A printed URL is its own target: it opens at once.
    let plain = cell(&view, cx, 1, 10);
    cx.simulate_click(plain, link_modifiers());
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://example.com/plain")
    );

    // Anything but http(s) never opens.
    let file = cell(&view, cx, 2, 1);
    cx.simulate_click(file, link_modifiers());
    cx.dispatch_action(ConfirmPrompt);
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://example.com/plain")
    );

    // Without the modifier a click selects instead.
    cx.simulate_click(plain, Modifiers::default());
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://example.com/plain")
    );
}

#[gpui::test]
fn notifications_are_rate_limited(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    let seen = events(&view, cx);
    wait_running(&view, cx);

    shells.print(
        0,
        "\x1b]9;first\x07\x1b]9;second\x07\x1b]777;notify;Build;done\x07",
    );
    wait_for(cx, "a notification", |_| {
        seen.borrow()
            .iter()
            .any(|e| matches!(e, TerminalEvent::Notified { .. }))
    });
    let notified: Vec<TerminalEvent> = seen
        .borrow()
        .iter()
        .filter(|e| matches!(e, TerminalEvent::Notified { .. }))
        .cloned()
        .collect();
    assert_eq!(
        notified,
        vec![TerminalEvent::Notified {
            title: String::new(),
            body: "first".to_owned()
        }]
    );
}

#[gpui::test]
fn tui_buttons_follow_the_command_on_the_prompt_line(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    wait_running(&view, cx);

    // The shell echoed the typed command; Enter runs it and nano opens the alternate screen.
    shells.print(0, "deploy@web-1:~$ nano /etc/hosts");
    settle(cx);
    cx.simulate_keystrokes("enter");
    shells.print(0, "\r\n\x1b[?1049h  GNU nano  ");
    wait_for(cx, "the nano buttons", |cx| {
        view.read_with(cx, |view, _| view.tui_profile().map(|p| p.name.clone()))
            == Some("nano".to_owned())
    });
    let before = shells.typed(0).len();
    view.update(cx, |view, cx| view.press_tui_button(0, cx));
    settle(cx);
    assert_eq!(
        &shells.typed(0).as_bytes()[before..],
        b"\x0f",
        "Save is Ctrl+O"
    );

    shells.print(0, "\x1b[?1049l");
    wait_for(cx, "the bar to go away", |cx| {
        view.read_with(cx, |view, _| view.tui_profile().is_none())
    });
}

#[gpui::test]
fn a_lone_escape_from_a_tui_button_is_sent_apart(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    wait_running(&view, cx);

    // Fast typing: Enter goes out before the echo; the typed text still names the app.
    cx.simulate_input("vim notes.txt");
    cx.simulate_keystrokes("enter");
    shells.print(0, "\x1b[?1049h");
    wait_for(cx, "the vim buttons", |cx| {
        view.read_with(cx, |view, _| view.tui_profile().map(|p| p.name.clone()))
            == Some("vim".to_owned())
    });
    let quit = view.read_with(cx, |view, _| {
        view.tui_profile()
            .and_then(|p| p.buttons.iter().position(|b| b.keys == "Esc :q Enter"))
            .unwrap()
    });
    let before = shells.typed(0).len();
    view.update(cx, |view, cx| view.press_tui_button(quit, cx));
    cx.run_until_parked();
    assert_eq!(&shells.typed(0)[before..], "\x1b", "Escape goes out alone");
    cx.executor().advance_clock(Duration::from_millis(150));
    cx.run_until_parked();
    assert_eq!(&shells.typed(0)[before..], "\x1b:q\r");
}

#[gpui::test]
fn mouse_selects_copies_and_reports_to_full_screen_apps(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    wait_running(&view, cx);
    shells.print(0, "hello world\r\n");
    wait_for(cx, "the text", |cx| screen(&view, cx).contains("hello"));

    let start = cell(&view, cx, 0, 0);
    let end = cell(&view, cx, 0, 4);
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    cx.dispatch_action(Copy);
    assert_eq!(
        cx.read_from_clipboard().and_then(|i| i.text()).as_deref(),
        Some("hello")
    );

    // Click reporting with SGR coordinates; Shift keeps the mouse local.
    shells.print(0, "\x1b[?1000h\x1b[?1006h");
    settle(cx);
    let before = shells.typed(0).len();
    let target = cell(&view, cx, 2, 3);
    cx.simulate_click(target, Modifiers::default());
    assert_eq!(&shells.typed(0)[before..], "\x1b[<0;4;3M\x1b[<0;4;3m");
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    cx.simulate_click(target, shift);
    assert_eq!(shells.typed(0).len(), before + 18, "no report with Shift");
}

#[cfg(not(target_os = "macos"))]
#[gpui::test]
fn ctrl_c_copies_a_selection_and_interrupts_without_one(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    wait_running(&view, cx);
    shells.print(0, "copy me\r\n");
    wait_for(cx, "the text", |cx| screen(&view, cx).contains("copy me"));

    let start = cell(&view, cx, 0, 0);
    let end = cell(&view, cx, 0, 3);
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    cx.simulate_keystrokes("ctrl-c");
    assert_eq!(
        cx.read_from_clipboard().and_then(|i| i.text()).as_deref(),
        Some("copy")
    );
    assert_eq!(shells.typed(0), "");
    cx.simulate_keystrokes("ctrl-c");
    assert_eq!(
        shells.typed(0),
        "\x03",
        "the selection is gone, Ctrl+C interrupts"
    );
}

#[gpui::test]
fn wheel_scrolls_back_or_sends_arrows_in_full_screen_apps(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    wait_running(&view, cx);
    let lines: String = (1..=200).map(|n| format!("line {n}\r\n")).collect();
    shells.print(0, &lines);
    wait_for(cx, "the lines", |cx| screen(&view, cx).contains("line 200"));

    let middle = cell(&view, cx, 3, 3);
    let wheel = |lines: f32| ScrollEvent {
        position: middle,
        delta: ScrollDelta::Lines(point(0., lines)),
        ..ScrollEvent::default()
    };
    cx.simulate_event(wheel(3.0));
    assert_eq!(
        view.read_with(cx, |view, _| view.model.lock().scroll_offset()),
        3
    );
    cx.simulate_input("x");
    assert_eq!(
        view.read_with(cx, |view, _| view.model.lock().scroll_offset()),
        0,
        "typing returns to the live screen"
    );

    shells.print(0, "\x1b[?1049h");
    settle(cx);
    let before = shells.typed(0).len();
    cx.simulate_event(wheel(2.0));
    assert_eq!(&shells.typed(0)[before..], "\x1b[A\x1b[A");
}

#[gpui::test]
fn search_finds_and_shows_older_matches(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    wait_running(&view, cx);
    let lines: String = (1..=300).map(|n| format!("entry {n}\r\n")).collect();
    shells.print(0, &lines);
    wait_for(cx, "the entries", |cx| {
        screen(&view, cx).contains("entry 300")
    });

    cx.dispatch_action(Find);
    settle(cx);
    let input = view.read_with(cx, |view, _| view.search.as_ref().unwrap().input.clone());
    cx.update(|window, cx| input.update(cx, |input, cx| input.set_value("entry 42", window, cx)));
    view.update(cx, |view, cx| view.run_search(cx));
    settle(cx);
    let (found, current_row) = view.read_with(cx, |view, _| {
        let search = view.search.as_ref().unwrap();
        let current = search.results.current().unwrap();
        let viewport = crate::view::keyboard::viewport_of(view.model.lock().as_ref());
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

#[gpui::test]
fn an_ended_shell_reopens_with_enter(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    wait_running(&view, cx);

    shells.exit(0, Some(3));
    wait_for(cx, "the exit", |cx| {
        view.read_with(cx, |view, _| {
            *view.state() == ShellState::Exited { code: Some(3) }
        })
    });
    cx.simulate_keystrokes("enter");
    wait_for(cx, "a second shell", |cx| {
        shells.count() == 2 && view.read_with(cx, |view, _| view.state().is_running())
    });
}

#[gpui::test]
fn ime_composition_shows_at_the_cursor_and_commits_as_typing(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    wait_running(&view, cx);

    view.update_in(cx, |view, window, cx| {
        view.replace_and_mark_text_in_range(None, "ni", None, window, cx);
    });
    settle(cx);
    assert_eq!(shells.typed(0), "", "a composition is not typed yet");
    let shown = view.read_with(cx, |view, _| {
        let frame = view.draw.frame.as_ref().expect("a frame");
        (frame.marked.is_some(), frame.cursor.is_none())
    });
    assert_eq!(shown, (true, true), "the composition replaces the cursor");

    view.update_in(cx, |view, window, cx| {
        view.replace_text_in_range(None, "你好", window, cx);
    });
    settle(cx);
    assert_eq!(shells.typed(0), "你好");
    assert!(view.read_with(cx, |view, _| view.marked_text.is_none()));
}

#[gpui::test]
fn files_dropped_on_a_local_terminal_are_typed_quoted(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    wait_running(&view, cx);
    let dropped = ExternalPaths(vec![PathBuf::from("/tmp/it's $(x).txt")].into());
    view.update_in(cx, |view, window, cx| {
        view.on_drop_files(&dropped, window, cx)
    });
    settle(cx);
    let expected = if cfg!(windows) {
        "'/tmp/it''s $(x).txt' "
    } else {
        "'/tmp/it'\\''s $(x).txt' "
    };
    assert_eq!(shells.typed(0), expected);
}

#[gpui::test]
fn files_dropped_on_a_remote_terminal_go_to_the_app(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let fake = FakeCore::builder()
        .terminals(FakeTerminalFactory::blank())
        .build();
    let (view, cx) = open(cx, fake.core.clone(), TerminalSource::Host(WEB_1));
    let seen = events(&view, cx);
    wait_running(&view, cx);
    let session = view.read_with(cx, |view, _| view.session()).unwrap();
    let dropped = ExternalPaths(vec![PathBuf::from("/tmp/a b.txt")].into());
    view.update_in(cx, |view, window, cx| {
        view.on_drop_files(&dropped, window, cx)
    });
    settle(cx);
    let upload = TerminalEvent::FilesDropped {
        paths: vec![PathBuf::from("/tmp/a b.txt")],
        session,
        cwd: None,
    };
    assert!(seen.borrow().contains(&upload));
}

#[gpui::test]
fn remote_terminals_reopen_after_a_reconnect(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let fake = FakeCore::builder()
        .terminals(FakeTerminalFactory::blank())
        .build();
    let (view, cx) = open(cx, fake.core.clone(), TerminalSource::Host(WEB_1));
    wait_running(&view, cx);
    let session = view.read_with(cx, |view, _| view.session()).unwrap();
    let generation = view.read_with(cx, |view, _| view.shell.generation);

    fake.sessions.drop_connection(session).unwrap();
    wait_for(cx, "the shell to reopen", |cx| {
        view.read_with(cx, |view, _| {
            view.shell.generation > generation && view.state().is_running()
        })
    });
    assert!(screen(&view, cx).contains("reconnected"));
    assert_eq!(view.read_with(cx, |view, _| view.session()), Some(session));
}

#[gpui::test]
fn a_failed_connection_shows_why_and_retries(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let fake = FakeCore::builder().build();
    fake.sessions
        .fail_next_connect(WEB_1, KError::Connection("refused".to_owned()));
    let (view, cx) = open(cx, fake.core.clone(), TerminalSource::Host(WEB_1));
    wait_for(cx, "the failure", |cx| {
        view.read_with(cx, |view, _| {
            matches!(view.state(), ShellState::Failed { message } if message.contains("refused"))
        })
    });
    view.update_in(cx, |view, window, cx| view.reopen(window, cx));
    wait_running(&view, cx);
}

#[gpui::test]
fn focus_changes_are_reported_when_asked(cx: &mut TestAppContext) {
    let runtime = runtime();
    let _rt = runtime.enter();
    let shells = ProbeShells::default();
    let (view, cx) = open(cx, probe_core(&shells), TerminalSource::local());
    wait_running(&view, cx);
    shells.print(0, "\x1b[?1004h");
    settle(cx);

    cx.update(|window, cx| window.blur(cx));
    settle(cx);
    let handle = view.clone();
    cx.update(|window, cx| window.focus(&handle.focus_handle(cx), cx));
    settle(cx);
    assert_eq!(shells.typed(0), "\x1b[O\x1b[I");
}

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
    wait_for(cx, "100k lines", |cx| {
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
