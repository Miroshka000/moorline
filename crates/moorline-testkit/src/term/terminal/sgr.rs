//! SGR (`CSI … m`): the pen the next characters are printed with.

use moorline_api::term::{CellAttrs, TermColor, Underline};
use std::sync::Arc;

/// Style of the next printed character, hyperlink included.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Pen {
    pub(super) fg: TermColor,
    pub(super) bg: TermColor,
    pub(super) underline_color: Option<TermColor>,
    pub(super) attrs: CellAttrs,
    /// OSC 8 target; SGR 0 leaves it alone.
    pub(super) hyperlink: Option<Arc<str>>,
}

impl Default for Pen {
    fn default() -> Self {
        Self {
            fg: TermColor::Default,
            bg: TermColor::Default,
            underline_color: None,
            attrs: CellAttrs::default(),
            hyperlink: None,
        }
    }
}

impl Pen {
    /// Applies the parameters of one SGR sequence.
    pub(super) fn apply_sgr(&mut self, params: &str) {
        let groups: Vec<&str> = if params.is_empty() {
            vec!["0"]
        } else {
            params.split(';').collect()
        };
        let mut i = 0;
        while i < groups.len() {
            i += self.apply_group(&groups[i..]);
        }
    }

    /// Applies `groups[0]`; returns how many groups it used (extended colours take several).
    fn apply_group(&mut self, groups: &[&str]) -> usize {
        let subs: Vec<u16> = groups[0]
            .split(':')
            .map(|s| s.parse().unwrap_or(0))
            .collect();
        let code = subs.first().copied().unwrap_or(0);
        match code {
            38 | 48 | 58 => {
                let (color, used) = extended_color(&subs[1..], &groups[1..]);
                match (code, color) {
                    (38, Some(color)) => self.fg = color,
                    (48, Some(color)) => self.bg = color,
                    (_, color) if code == 58 => self.underline_color = color,
                    _ => {}
                }
                used
            }
            30..=37 => self.set_fg(code - 30),
            90..=97 => self.set_fg(code - 90 + 8),
            40..=47 => self.set_bg(code - 40),
            100..=107 => self.set_bg(code - 100 + 8),
            4 => {
                self.attrs.underline = underline_style(subs.get(1).copied().unwrap_or(1));
                1
            }
            _ => {
                self.flag(code);
                1
            }
        }
    }

    fn set_fg(&mut self, index: u16) -> usize {
        self.fg = TermColor::Indexed(u8::try_from(index).unwrap_or(7));
        1
    }

    fn set_bg(&mut self, index: u16) -> usize {
        self.bg = TermColor::Indexed(u8::try_from(index).unwrap_or(0));
        1
    }

    fn flag(&mut self, code: u16) {
        let a = &mut self.attrs;
        match code {
            0 => {
                *a = CellAttrs::default();
                self.fg = TermColor::Default;
                self.bg = TermColor::Default;
                self.underline_color = None;
            }
            1 => a.bold = true,
            2 => a.dim = true,
            3 => a.italic = true,
            5 | 6 => a.blink = true,
            7 => a.inverse = true,
            8 => a.invisible = true,
            9 => a.strikethrough = true,
            21 => a.underline = Underline::Double,
            22 => (a.bold, a.dim) = (false, false),
            23 => a.italic = false,
            24 => a.underline = Underline::None,
            25 => a.blink = false,
            27 => a.inverse = false,
            28 => a.invisible = false,
            29 => a.strikethrough = false,
            39 => self.fg = TermColor::Default,
            49 => self.bg = TermColor::Default,
            53 => a.overline = true,
            55 => a.overline = false,
            59 => self.underline_color = None,
            _ => {}
        }
    }
}

fn underline_style(sub: u16) -> Underline {
    match sub {
        0 => Underline::None,
        2 => Underline::Double,
        3 => Underline::Curly,
        4 => Underline::Dotted,
        5 => Underline::Dashed,
        _ => Underline::Single,
    }
}

/// `5;n` or `2;r;g;b`, in colon sub-parameters (`38:2::r:g:b`) or in the following groups.
fn extended_color(subs: &[u16], rest: &[&str]) -> (Option<TermColor>, usize) {
    let byte = |v: u16| u8::try_from(v).unwrap_or(u8::MAX);
    if !subs.is_empty() {
        let color = match subs {
            [5, n, ..] => Some(TermColor::Indexed(byte(*n))),
            [2, .., r, g, b] => Some(TermColor::Rgb(byte(*r), byte(*g), byte(*b))),
            _ => None,
        };
        return (color, 1);
    }
    let num = |i: usize| rest.get(i).and_then(|s| s.parse::<u16>().ok()).unwrap_or(0);
    match rest.first().copied() {
        Some("5") => (Some(TermColor::Indexed(byte(num(1)))), 3),
        Some("2") => (
            Some(TermColor::Rgb(byte(num(1)), byte(num(2)), byte(num(3)))),
            5,
        ),
        _ => (None, 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_attributes_and_reset() {
        let mut pen = Pen::default();
        pen.apply_sgr("1;4:3;38;2;255;128;0;48;5;22");
        assert!(pen.attrs.bold);
        assert_eq!(pen.attrs.underline, Underline::Curly);
        assert_eq!(pen.fg, TermColor::Rgb(255, 128, 0));
        assert_eq!(pen.bg, TermColor::Indexed(22));
        pen.apply_sgr("38:2::1:2:3;94");
        assert_eq!(pen.fg, TermColor::Indexed(12));
        pen.hyperlink = Some("https://example.com".into());
        pen.apply_sgr("");
        assert_eq!(pen.fg, TermColor::Default);
        assert!(!pen.attrs.bold);
        assert!(pen.hyperlink.is_some(), "SGR 0 keeps the hyperlink");
    }
}
