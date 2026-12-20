use super::alerts::Title;
use super::colors::Palette;
use super::config::TermConfig;
use super::events::EventQueue;
use super::image_cache::ImageCache;
use super::images::placements;
use super::input;
use super::replies::Replies;
use super::runs::visible_lines;
use super::search::search;
use super::selection::Selection;
use super::signals::Signals;
use super::text::{Point, hyperlink_at, text_between};
use super::viewport::{DamageTracker, Viewport, cursor, scrollback_len, to_stable};
use super::zones::Zones;
use moorline_api::term::{
    CommandZone, Cursor, Damage, GridPoint, ImagePlacement, Key, Line, Modifiers, MouseAction,
    MouseButton, MouseReporting, Outbound, SearchMatch, SelectionMode, TermEvent, TermSize,
    TerminalModel,
};
use std::cell::RefCell;
use std::sync::Arc;
use termwiz::escape::parser::Parser;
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
    pub(super) parser: Parser,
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
            parser: Parser::new(),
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
    fn point(&self, at: GridPoint) -> Point {
        Point {
            row: to_stable(at.row, self.top()),
            col: usize::from(at.col),
        }
    }

    fn top(&self) -> wezterm_term::StableRowIndex {
        self.viewport.top(self.term.borrow().screen())
    }
}

fn terminal_size(size: TermSize) -> TerminalSize {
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

impl TerminalModel for WeztermTerminal {
    fn advance(&mut self, bytes: &[u8]) -> Outbound {
        self.feed(bytes)
    }

    fn resize(&mut self, size: TermSize) {
        self.term.get_mut().resize(terminal_size(size));
        self.size = size;
        self.viewport.follow_output();
        self.selection = None;
        self.damage.invalidate();
    }

    fn size(&self) -> TermSize {
        self.size
    }

    fn visible_lines(&self) -> Vec<Line> {
        let top = self.top();
        visible_lines(&mut self.term.borrow_mut(), top, &self.palette)
    }

    fn images(&self) -> Vec<ImagePlacement> {
        let top = self.top();
        let mut term = self.term.borrow_mut();
        let screen = term.screen_mut();
        let rows = top..to_stable(i64::try_from(screen.physical_rows).unwrap_or(0), top);
        placements(screen, rows, &mut self.images.borrow_mut())
    }

    fn cursor(&self) -> Cursor {
        cursor(&self.term.borrow(), &self.viewport)
    }

    fn take_damage(&mut self) -> Damage {
        self.damage.take(self.term.get_mut(), &self.viewport)
    }

    fn take_events(&mut self) -> Vec<TermEvent> {
        self.events.take()
    }

    fn title(&self) -> String {
        self.title.current()
    }

    fn is_alt_screen(&self) -> bool {
        self.term.borrow().is_alt_screen_active()
    }

    fn encode_key(&self, key: &Key, mods: Modifiers) -> Outbound {
        input::encode_key(&mut self.term.borrow_mut(), &self.replies, key, mods)
    }

    fn encode_paste(&self, text: &str) -> Outbound {
        input::encode_paste(&mut self.term.borrow_mut(), &self.replies, text)
    }

    fn encode_mouse(
        &self,
        button: MouseButton,
        action: MouseAction,
        at: GridPoint,
        mods: Modifiers,
    ) -> Option<Outbound> {
        let offset = i64::try_from(self.scroll_offset()).unwrap_or(i64::MAX);
        // Viewport row → row of the live screen; the scrollback is not the app's.
        let y = at.row.checked_sub(offset).filter(|y| *y >= 0)?;
        let at = (usize::from(at.col), y);
        let mut term = self.term.borrow_mut();
        input::encode_mouse(&mut term, &self.replies, (button, action), at, mods)
    }

    fn mouse_reporting(&self) -> MouseReporting {
        input::mouse_reporting(&self.term.borrow())
    }

    fn encode_focus(&self, focused: bool) -> Option<Outbound> {
        input::encode_focus(&mut self.term.borrow_mut(), &self.replies, focused)
    }

    fn scrollback_len(&self) -> usize {
        scrollback_len(self.term.borrow().screen())
    }

    fn scroll_offset(&self) -> usize {
        self.viewport.offset(self.term.borrow().screen())
    }

    fn scroll_to(&mut self, offset: usize) {
        self.viewport
            .scroll_to(self.term.get_mut().screen(), offset);
    }

    fn select(&mut self, from: GridPoint, to: GridPoint, mode: SelectionMode) {
        self.selection = Some(Selection::new(self.point(from), self.point(to), mode));
    }

    fn clear_selection(&mut self) {
        self.selection = None;
    }

    fn selection_text(&self) -> Option<String> {
        self.selection?.text(self.term.borrow_mut().screen_mut())
    }

    fn selection_range(&self) -> Option<(GridPoint, GridPoint)> {
        let top = self.top();
        self.selection?
            .grid_bounds(self.term.borrow_mut().screen_mut(), top)
    }

    fn search(&self, pattern: &str, regex: bool, case_sensitive: bool) -> Vec<SearchMatch> {
        let top = self.top();
        let mut term = self.term.borrow_mut();
        search(term.screen_mut(), top, pattern, regex, case_sensitive)
    }

    fn hyperlink_at(&self, at: GridPoint) -> Option<Arc<str>> {
        let point = self.point(at);
        hyperlink_at(self.term.borrow_mut().screen_mut(), point)
    }

    fn command_zones(&self) -> Vec<CommandZone> {
        if self.is_alt_screen() {
            return Vec::new();
        }
        self.zones.command_zones(self.top())
    }

    fn text_in_rows(&self, from: i64, to: i64) -> String {
        let start = self.point(GridPoint { row: from, col: 0 });
        let end = Point {
            col: usize::MAX,
            ..self.point(GridPoint { row: to, col: 0 })
        };
        text_between(self.term.borrow_mut().screen_mut(), start, end)
    }
}
