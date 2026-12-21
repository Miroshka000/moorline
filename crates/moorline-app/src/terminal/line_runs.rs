use gpui::{
    Font, FontStyle, FontWeight, Hsla, StrikethroughStyle, TextRun, UnderlineStyle, px, rgb,
};
use moorline_api::term::{CellAttrs, Line, StyledRun, TermColor, Underline};

/// xterm's sixteen base colors.
const ANSI: [u32; 16] = [
    0x000000, 0xcd0000, 0x00cd00, 0xcdcd00, 0x0000ee, 0xcd00cd, 0x00cdcd, 0xe5e5e5, 0x7f7f7f,
    0xff0000, 0x00ff00, 0xffff00, 0x5c5cff, 0xff00ff, 0x00ffff, 0xffffff,
];
/// Steps of the 6×6×6 color cube (indexes 16–231).
const CUBE_STEPS: [u32; 6] = [0x00, 0x5f, 0x87, 0xaf, 0xd7, 0xff];
/// How faint dim text is.
const DIM_OPACITY: f32 = 0.6;

/// Default colors and font of a terminal, from the app theme.
#[derive(Debug, Clone)]
pub struct TermStyle {
    pub font: Font,
    pub foreground: Hsla,
    pub background: Hsla,
    pub cursor: Hsla,
}

/// One drawable line: its text and gpui runs, with the cursor cell inverted when it is here.
pub fn line_runs(
    line: &Line,
    style: &TermStyle,
    cursor_col: Option<u16>,
) -> (String, Vec<TextRun>) {
    let mut text = String::new();
    let mut runs: Vec<TextRun> = Vec::new();
    let mut col: u16 = 0;
    for run in &line.runs {
        if run.col > col {
            push_cells(
                &mut text,
                &mut runs,
                &" ".repeat(usize::from(run.col - col)),
                plain(style),
                col,
                cursor_col,
                style,
            );
            col = run.col;
        }
        push_cells(
            &mut text,
            &mut runs,
            &run.text,
            run_style(run, style),
            col,
            cursor_col,
            style,
        );
        col = col.saturating_add(run.cells.max(1));
    }
    if let Some(cursor) = cursor_col
        && cursor >= col
    {
        let gap = " ".repeat(usize::from(cursor - col) + 1);
        push_cells(
            &mut text,
            &mut runs,
            &gap,
            plain(style),
            col,
            cursor_col,
            style,
        );
    }
    (text, runs)
}

/// Appends `cells` starting at column `start`, splitting out the cursor cell.
fn push_cells(
    text: &mut String,
    runs: &mut Vec<TextRun>,
    cells: &str,
    run: TextRun,
    start: u16,
    cursor_col: Option<u16>,
    style: &TermStyle,
) {
    let cursor_at = cursor_col
        .and_then(|cursor| cursor.checked_sub(start))
        .map(usize::from)
        .filter(|offset| *offset < cells.chars().count());
    let Some(offset) = cursor_at else {
        push(text, runs, cells, run);
        return;
    };
    let split = cells
        .char_indices()
        .nth(offset)
        .map_or(cells.len(), |(i, _)| i);
    let (before, rest) = cells.split_at(split);
    let cursor_len = rest.chars().next().map_or(0, char::len_utf8);
    let (under, after) = rest.split_at(cursor_len);
    push(text, runs, before, run.clone());
    let mut cursor = run.clone();
    cursor.color = style.background;
    cursor.background_color = Some(style.cursor);
    push(text, runs, under, cursor);
    push(text, runs, after, run);
}

fn push(text: &mut String, runs: &mut Vec<TextRun>, piece: &str, mut run: TextRun) {
    if piece.is_empty() {
        return;
    }
    text.push_str(piece);
    run.len = piece.len();
    runs.push(run);
}

fn plain(style: &TermStyle) -> TextRun {
    TextRun {
        len: 0,
        font: style.font.clone(),
        color: style.foreground,
        background_color: None,
        underline: None,
        strikethrough: None,
    }
}

fn run_style(run: &StyledRun, style: &TermStyle) -> TextRun {
    let attrs = run.attrs;
    let mut fg = color(run.fg, style.foreground);
    let mut bg = match run.bg {
        TermColor::Default => None,
        other => Some(color(other, style.background)),
    };
    if attrs.inverse {
        let swapped_fg = bg.unwrap_or(style.background);
        bg = Some(fg);
        fg = swapped_fg;
    }
    if attrs.dim {
        fg = fg.opacity(DIM_OPACITY);
    }
    if attrs.invisible {
        fg = bg.unwrap_or(style.background);
    }
    let mut font = style.font.clone();
    if attrs.bold {
        font.weight = FontWeight::BOLD;
    }
    if attrs.italic {
        font.style = FontStyle::Italic;
    }
    TextRun {
        len: 0,
        font,
        color: fg,
        background_color: bg,
        underline: underline(attrs, fg),
        strikethrough: attrs.strikethrough.then_some(StrikethroughStyle {
            thickness: px(1.),
            color: Some(fg),
        }),
    }
}

fn underline(attrs: CellAttrs, color: Hsla) -> Option<UnderlineStyle> {
    (attrs.underline != Underline::None).then_some(UnderlineStyle {
        thickness: px(1.),
        color: Some(color),
        wavy: attrs.underline == Underline::Curly,
    })
}

/// A terminal color in the theme: `Default` is the theme's own.
pub fn color(color: TermColor, default: Hsla) -> Hsla {
    match color {
        TermColor::Default => default,
        TermColor::Indexed(index) => indexed(index),
        TermColor::Rgb(r, g, b) => rgb(u32::from_be_bytes([0, r, g, b])).into(),
    }
}

fn indexed(index: u8) -> Hsla {
    let hex = match index {
        0..=15 => ANSI[usize::from(index)],
        16..=231 => {
            let cube = u32::from(index - 16);
            let step = |n: u32| CUBE_STEPS[n as usize];
            (step(cube / 36) << 16) | (step(cube / 6 % 6) << 8) | step(cube % 6)
        }
        232..=255 => {
            let level = 8 + 10 * u32::from(index - 232);
            (level << 16) | (level << 8) | level
        }
    };
    rgb(hex).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style() -> TermStyle {
        TermStyle {
            font: gpui::font("Mono"),
            foreground: gpui::white(),
            background: gpui::black(),
            cursor: rgb(0x00ff00).into(),
        }
    }

    fn run(col: u16, text: &str) -> StyledRun {
        StyledRun {
            col,
            text: text.to_owned(),
            cells: text.chars().count() as u16,
            fg: TermColor::Indexed(2),
            bg: TermColor::Default,
            underline_color: None,
            attrs: CellAttrs::default(),
            hyperlink: None,
        }
    }

    #[test]
    fn gaps_between_runs_become_spaces() {
        let line = Line {
            row: 0,
            runs: vec![run(0, "ls"), run(4, "app")],
            wrapped: false,
        };
        let (text, runs) = line_runs(&line, &style(), None);
        assert_eq!(text, "ls  app");
        assert_eq!(runs.iter().map(|r| r.len).sum::<usize>(), text.len());
    }

    #[test]
    fn the_cursor_cell_gets_its_own_run() {
        let line = Line {
            row: 0,
            runs: vec![run(0, "abc")],
            wrapped: false,
        };
        let (text, runs) = line_runs(&line, &style(), Some(1));
        assert_eq!(text, "abc");
        assert_eq!(runs.len(), 3);
        assert_eq!(runs[1].background_color, Some(style().cursor));
        let (text, runs) = line_runs(&line, &style(), Some(5));
        assert_eq!(text, "abc   ");
        assert_eq!(
            runs.last().and_then(|r| r.background_color),
            Some(style().cursor)
        );
    }

    #[test]
    fn palette_indexes_cover_ansi_cube_and_gray() {
        assert_eq!(indexed(1), rgb(0xcd0000).into());
        assert_eq!(indexed(16), rgb(0x000000).into());
        assert_eq!(indexed(231), rgb(0xffffff).into());
        assert_eq!(indexed(232), rgb(0x080808).into());
    }
}
