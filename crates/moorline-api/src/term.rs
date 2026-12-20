//! Terminal emulator model. `moorline-term` implements [`TerminalModel`] on top of
//! `wezterm-term`; `moorline-ui-term` renders it with gpui. Neither crate may import
//! the other: they meet only here. Coordinates: `row` 0 = top of the *viewport*,
//! negative rows reach into scrollback via [`TerminalModel::scroll_offset`].
//!
//! Threading: a model is `Send` but not `Sync`. The view keeps it behind a `Mutex`; the output
//! task feeds [`TerminalModel::advance`] at most [`ADVANCE_CHUNK_BYTES`] at a time and releases
//! the lock between chunks, so rendering never waits behind a large burst of output.

use crate::KResult;
use crate::ssh::{PtyRequest, ShellHandle};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Largest slice of output fed to [`TerminalModel::advance`] under one lock.
pub const ADVANCE_CHUNK_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TermSize {
    pub cols: u16,
    pub rows: u16,
    pub cell_width_px: u16,
    pub cell_height_px: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TermColor {
    Default,
    /// 0..=255 palette index (resolved by the view's theme).
    Indexed(u8),
    Rgb(u8, u8, u8),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct CellAttrs {
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub underline: Underline,
    pub blink: bool,
    pub inverse: bool,
    pub invisible: bool,
    pub strikethrough: bool,
    pub overline: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Underline {
    #[default]
    None,
    Single,
    Double,
    Curly,
    Dotted,
    Dashed,
}

/// A run of cells with identical style. The view shapes each run as one text run
/// (this is what makes font ligatures work).
#[derive(Debug, Clone, PartialEq)]
pub struct StyledRun {
    pub col: u16,
    /// Grapheme clusters joined; wide chars occupy 2 cells.
    pub text: String,
    pub cells: u16,
    pub fg: TermColor,
    pub bg: TermColor,
    pub underline_color: Option<TermColor>,
    pub attrs: CellAttrs,
    /// OSC 8 target. Comes from the remote: the view opens only `http`/`https` links, on
    /// Ctrl/Cmd+click, after showing the full URL.
    pub hyperlink: Option<Arc<str>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub row: i64,
    pub runs: Vec<StyledRun>,
    /// Soft-wrapped into the next line (selection/copy joins them).
    pub wrapped: bool,
}

/// An image placed on the grid (Sixel, Kitty graphics, iTerm2 inline).
#[derive(Debug, Clone)]
pub struct ImagePlacement {
    pub image_id: u64,
    /// Cell where the top-left corner sits (viewport coords, may be negative).
    pub row: i64,
    pub col: u16,
    pub cols: u16,
    pub rows: u16,
    pub z_index: i32,
    /// Decoded RGBA8, shared; `image_id` stays stable so the view can cache the texture.
    pub rgba: Arc<Vec<u8>>,
    pub width_px: u32,
    pub height_px: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorShape {
    Block,
    Underline,
    Bar,
    Hidden,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    pub row: i64,
    pub col: u16,
    pub shape: CursorShape,
    pub blinking: bool,
}

/// What changed since the last [`TerminalModel::take_damage`].
#[derive(Debug, Clone, Default)]
pub struct Damage {
    pub full: bool,
    pub rows: Vec<i64>,
    pub scrolled_by: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseReporting {
    Off,
    Click,
    Drag,
    Motion,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modifiers {
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
    pub super_: bool,
}

/// Key in a platform-neutral form. The view converts gpui keystrokes into this.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Enter,
    Tab,
    Backspace,
    Escape,
    Delete,
    Insert,
    Home,
    End,
    PageUp,
    PageDown,
    Up,
    Down,
    Left,
    Right,
    F(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Middle,
    Right,
    WheelUp,
    WheelDown,
    WheelLeft,
    WheelRight,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseAction {
    Press,
    Release,
    Move,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridPoint {
    pub row: i64,
    pub col: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionMode {
    Simple,
    Word,
    Line,
    Block,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchMatch {
    pub start: GridPoint,
    pub end: GridPoint,
}

/// OSC 133 semantic prompt zones: lets the UI jump between commands and copy one command's output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandZone {
    pub prompt_start: i64,
    pub output_start: Option<i64>,
    pub output_end: Option<i64>,
    pub exit_code: Option<i32>,
    /// Command line text if the shell reported it.
    pub command: Option<String>,
}

/// Side effects the model reports to the view (drained by [`TerminalModel::take_events`]).
#[derive(Debug, Clone, PartialEq)]
pub enum TermEvent {
    Bell,
    Title(String),
    /// OSC 7 — the SFTP panel follows this.
    WorkingDirectory(String),
    /// OSC 52 write request: the view MUST ask the user before touching the clipboard.
    ClipboardWrite(String),
    /// Alternate screen entered/left (TUI apps like vim, htop, nano).
    AltScreen(bool),
    CommandStarted {
        command: Option<String>,
    },
    CommandFinished {
        exit_code: Option<i32>,
    },
    /// Desktop notification (OSC 9 / OSC 777). The view rate-limits them per terminal.
    Notify {
        title: String,
        body: String,
    },
}

/// Bytes the model wants sent back to the remote (terminal responses, encoded input).
pub type Outbound = Vec<u8>;

/// Creates terminal models. Implemented by `moorline-term` (wezterm-term), faked by testkit.
pub trait TerminalFactory: Send + Sync + 'static {
    fn create(&self, size: TermSize, scrollback_lines: usize) -> Box<dyn TerminalModel>;
}

/// Local terminals on this machine (portable-pty). Implemented by `moorline-term`.
#[async_trait]
pub trait LocalShellSpawner: Send + Sync + 'static {
    /// Start `program` (default: the user's login shell) in `cwd` (default: home) inside a pty.
    /// The handle is the same as for an SSH shell, with `session = None`.
    async fn spawn(
        &self,
        pty: PtyRequest,
        program: Option<String>,
        cwd: Option<String>,
    ) -> KResult<ShellHandle>;
}

pub trait TerminalModel: Send + 'static {
    /// Feed remote output. Returns bytes to write back (DA/DSR replies etc.).
    fn advance(&mut self, bytes: &[u8]) -> Outbound;
    fn resize(&mut self, size: TermSize);
    fn size(&self) -> TermSize;

    // --- render ---
    /// Lines currently visible (taking `scroll_offset` into account), top to bottom.
    fn visible_lines(&self) -> Vec<Line>;
    fn images(&self) -> Vec<ImagePlacement>;
    fn cursor(&self) -> Cursor;
    fn take_damage(&mut self) -> Damage;
    fn take_events(&mut self) -> Vec<TermEvent>;
    fn title(&self) -> String;
    fn is_alt_screen(&self) -> bool;

    // --- input encoding (respects DECCKM, kitty keyboard protocol, bracketed paste, mouse modes) ---
    fn encode_key(&self, key: &Key, mods: Modifiers) -> Outbound;
    fn encode_paste(&self, text: &str) -> Outbound;
    fn encode_mouse(
        &self,
        button: MouseButton,
        action: MouseAction,
        at: GridPoint,
        mods: Modifiers,
    ) -> Option<Outbound>;
    fn mouse_reporting(&self) -> MouseReporting;
    fn encode_focus(&self, focused: bool) -> Option<Outbound>;

    // --- scrollback ---
    fn scrollback_len(&self) -> usize;
    /// 0 = bottom (live). Positive = lines scrolled up.
    fn scroll_offset(&self) -> usize;
    fn scroll_to(&mut self, offset: usize);

    // --- selection & search ---
    fn select(&mut self, from: GridPoint, to: GridPoint, mode: SelectionMode);
    fn clear_selection(&mut self);
    fn selection_text(&self) -> Option<String>;
    fn selection_range(&self) -> Option<(GridPoint, GridPoint)>;
    fn search(&self, pattern: &str, regex: bool, case_sensitive: bool) -> Vec<SearchMatch>;
    fn hyperlink_at(&self, at: GridPoint) -> Option<Arc<str>>;

    // --- semantic zones ---
    fn command_zones(&self) -> Vec<CommandZone>;
    fn text_in_rows(&self, from: i64, to: i64) -> String;
}

/// Contextual buttons for full-screen TUI apps. Profiles are TOML files
/// (`profiles/tui/*.toml`, user dir overrides built-ins). Parsed by `moorline-term`,
/// rendered as an overlay bar by `moorline-ui-term`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TuiProfile {
    pub name: String,
    pub matcher: TuiMatcher,
    pub buttons: Vec<TuiButton>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TuiMatcher {
    /// Regex on the command that started the alt screen (from OSC 133 / shell integration).
    pub command: Option<String>,
    /// Regex on the window title.
    pub title: Option<String>,
    #[serde(default = "yes")]
    pub alt_screen_only: bool,
}
fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TuiButton {
    pub label: String,
    /// Key chord in `C-o`, `M-x`, `Esc :wq Enter` notation; parsed by `moorline-term`.
    pub keys: String,
    pub icon: Option<String>,
    /// Shown in a secondary "more" menu instead of the bar.
    #[serde(default)]
    pub secondary: bool,
}

/// Matches a profile and turns a button's `keys` into bytes for the current model state.
pub trait TuiProfiles: Send + Sync {
    fn active_profile(
        &self,
        command: Option<&str>,
        title: &str,
        alt_screen: bool,
    ) -> Option<TuiProfile>;
    fn encode_button(
        &self,
        model: &dyn TerminalModel,
        button: &TuiButton,
    ) -> crate::KResult<Outbound>;
}
