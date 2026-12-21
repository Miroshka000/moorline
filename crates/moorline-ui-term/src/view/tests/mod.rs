//! The view in a gpui test window on fakes: shell I/O, keys, IME, paste, clipboard, links, TUI
//! buttons, notifications, mouse, file drops, search, shell exit and reconnect, scrolling 100k
//! lines. The probe shells here let a test hold the far end of every shell the view starts.

use super::prompt::REMOTE_PROMPT_ARM_DELAY;
use super::tui_bar::TUI_MORE_SELECTOR;
use super::{DropTarget, Prompt, ShellState, TerminalEvent, TerminalSource, TerminalView};
use crate::actions::{ConfirmPrompt, Copy, DismissPrompt, Find, Paste};
use crate::init;
use crate::search::Viewport;
use gpui::{
    ClipboardItem, Entity, EntityInputHandler, ExternalPaths, Focusable, Modifiers, MouseButton,
    Pixels, Point, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, point, px, size,
};
use moorline_api::KError;
use moorline_api::core::Core;
use moorline_testkit::fixtures::ids::WEB_1;
use moorline_testkit::{FakeCore, FakeTerminalFactory, fake_core};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[path = "../../../tests/support/window.rs"]
mod window;

use probe_shells::ProbeShells;
use window::*;

/// How long a test waits for the view (real time).
const WAIT: Duration = Duration::from_secs(20);

/// A core whose local shells are probes and whose terminals start blank.
fn probe_core(shells: &ProbeShells) -> Core {
    Core {
        local_shells: Arc::new(shells.clone()),
        terminals: Arc::new(FakeTerminalFactory::blank()),
        ..fake_core()
    }
}

fn wait_running(view: &Entity<TerminalView>, cx: &mut VisualTestContext) {
    wait_for(cx, "a running shell", WAIT, |cx| {
        view.read_with(cx, |view, _| view.state().is_running())
    });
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

/// The query the search bar shows results for ("" until a search finished).
fn results_text(view: &Entity<TerminalView>, cx: &mut VisualTestContext) -> String {
    view.read_with(cx, |view, _| {
        view.search
            .as_ref()
            .map(|search| search.results_text().to_owned())
            .unwrap_or_default()
    })
}

/// Lets a question from the remote arm, so that it takes a "yes".
fn arm(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(REMOTE_PROMPT_ARM_DELAY);
    settle(cx);
}

/// The text of the clipboard.
fn clipboard(cx: &mut VisualTestContext) -> Option<String> {
    cx.read_from_clipboard().and_then(|item| item.text())
}

fn link_modifiers() -> Modifiers {
    Modifiers {
        control: !cfg!(target_os = "macos"),
        platform: cfg!(target_os = "macos"),
        ..Modifiers::default()
    }
}

mod clipboard;
mod io;
mod lifecycle;
mod pointer;
mod probe_shells;
mod questions;
mod scrolling;
mod search;
mod theme_colours;
mod tui;
