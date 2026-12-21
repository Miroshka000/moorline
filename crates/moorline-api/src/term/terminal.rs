use super::{
    CommandZone, Cursor, Damage, GridPoint, ImagePlacement, Key, Line, Modifiers, MouseAction,
    MouseButton, MouseReporting, SearchMatch, SelectionMode, TermEvent, TermSize,
};
use std::sync::Arc;

/// Bytes the model wants sent back to the remote (terminal responses, encoded input).
pub type Outbound = Vec<u8>;

/// Creates terminal models. Implemented by `moorline-term` (wezterm-term), faked by testkit.
pub trait TerminalFactory: Send + Sync + 'static {
    fn create(&self, size: TermSize, scrollback_lines: usize) -> Box<dyn TerminalModel>;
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
    /// Drops control characters but tab, CR and LF, so pasted text never ends bracketed paste
    /// early (security finding I5-02).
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
