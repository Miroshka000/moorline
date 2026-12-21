use super::alerts::Title;
use super::colors::Palette;
use super::config::TermConfig;
use super::events::EventQueue;
use super::image_cache::ImageCache;
use super::output_parser::OutputParser;
use super::replies::Replies;
use super::selection::Selection;
use super::signals::Signals;
use super::text::Point;
use super::viewport::{DamageTracker, Viewport, to_stable};
use super::zones::Zones;
use moorline_api::term::{GridPoint, TermSize};
use std::cell::RefCell;
use std::sync::Arc;
use wezterm_term::{Clipboard, Terminal, TerminalSize};

/// Answer to XTVERSION (`CSI > q`).
const TERM_PROGRAM: &str = "Moorline";

/// `TerminalModel` on wezterm-term. `Send`, not `Sync`: the view keeps it behind a `Mutex`.
///
/// Besides OSC 133 shell integration, entering the alternate screen is reported as
/// `CommandStarted` with the command read off the prompt line (and leaving it as
/// `CommandFinished { exit_code: None }`) when no integration reported that command, so TUI
/// profiles match on plain servers too.
pub struct WeztermTerminal {
    // `&self` methods need `&mut` wezterm too: its encoders write, and its only correct line
    // accessor is `with_phys_lines_mut` (see `text::for_each_line`).
    pub(super) term: RefCell<Terminal>,
    pub(super) replies: Replies,
    pub(super) signals: Signals,
    pub(super) output: OutputParser,
    pub(super) events: EventQueue,
    pub(super) viewport: Viewport,
    pub(super) damage: DamageTracker,
    pub(super) zones: Zones,
    pub(super) selection: Option<Selection>,
    pub(super) palette: Palette,
    pub(super) title: Title,
    pub(super) images: RefCell<ImageCache>,
    pub(super) size: TermSize,
}

impl WeztermTerminal {
    /// A blank terminal keeping up to `scrollback_lines` lines above the screen.
    pub fn new(size: TermSize, scrollback_lines: usize) -> Self {
        let (replies, writer) = Replies::new();
        let config = Arc::new(TermConfig::new(scrollback_lines));
        let version = env!("CARGO_PKG_VERSION");
        let mut term = Terminal::new(
            terminal_size(size),
            config,
            TERM_PROGRAM,
            version,
            Box::new(writer),
        );
        let signals = Signals::default();
        term.set_notification_handler(Box::new(signals.clone()));
        let clipboard: Arc<dyn Clipboard> = Arc::new(signals.clone());
        term.set_clipboard(&clipboard);
        Self {
            term: RefCell::new(term),
            replies,
            signals,
            output: OutputParser::default(),
            events: EventQueue::default(),
            viewport: Viewport::default(),
            damage: DamageTracker::default(),
            zones: Zones::default(),
            selection: None,
            palette: Palette::default(),
            title: Title::default(),
            images: RefCell::new(ImageCache::default()),
            size,
        }
    }

    /// A viewport point in stable coordinates.
    pub(super) fn point(&self, at: GridPoint) -> Point {
        Point {
            row: to_stable(at.row, self.top()),
            col: usize::from(at.col),
        }
    }

    pub(super) fn top(&self) -> wezterm_term::StableRowIndex {
        self.viewport.top(self.term.borrow().screen())
    }
}

pub(super) fn terminal_size(size: TermSize) -> TerminalSize {
    let cols = usize::from(size.cols.max(1));
    let rows = usize::from(size.rows.max(1));
    TerminalSize {
        rows,
        cols,
        pixel_width: cols * usize::from(size.cell_width_px),
        pixel_height: rows * usize::from(size.cell_height_px),
        dpi: 0,
    }
}
