use std::sync::Arc;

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
