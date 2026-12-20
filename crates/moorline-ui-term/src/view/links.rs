//! Links under the pointer: OSC 8 hyperlinks and printed URLs light up while the open modifier
//! is held; a click opens them, after showing the URL when the screen does not show it.

use super::{Prompt, TerminalView};
use crate::links::{LineText, LinkSource, LinkTarget, url_at};
use gpui::{Context, Modifiers as GpuiModifiers, Pixels, Point, Window};
use moorline_api::term::{GridPoint, Line, StyledRun};

/// A link under the pointer while the open modifier is held.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct HoveredLink {
    pub row: i64,
    pub start_col: u16,
    pub end_col: u16,
    pub target: LinkTarget,
}

impl HoveredLink {
    /// Its row and first and last cell.
    pub(super) fn cells(&self) -> (i64, u16, u16) {
        (self.row, self.start_col, self.end_col)
    }
}

/// The modifier that turns a click into "open link": Cmd on macOS, Ctrl elsewhere.
pub(super) fn opens_links(modifiers: &GpuiModifiers) -> bool {
    if cfg!(target_os = "macos") {
        modifiers.platform
    } else {
        modifiers.control
    }
}

impl TerminalView {
    pub(super) fn update_hovered_link(
        &mut self,
        position: Point<Pixels>,
        modifiers: &GpuiModifiers,
        cx: &mut Context<Self>,
    ) {
        let hovered = if opens_links(modifiers) {
            self.link_at(position)
        } else {
            None
        };
        if hovered != self.pointer.hovered_link {
            self.pointer.hovered_link = hovered;
            cx.notify();
        }
    }

    /// The OSC 8 hyperlink or printed URL under `position`.
    pub(super) fn link_at(&self, position: Point<Pixels>) -> Option<HoveredLink> {
        let geometry = self.draw.geometry?;
        if !geometry.contains(position) {
            return None;
        }
        let hit = geometry.hit(position);
        let snapshot = self.draw.snapshot.as_ref()?;
        let line = snapshot.lines.iter().find(|line| line.row == hit.row)?;
        let at = GridPoint {
            row: hit.row,
            col: hit.col,
        };
        if let Some(uri) = self.model.lock().hyperlink_at(at) {
            let (start_col, end_col) = hyperlink_extent(line, &uri, hit.col);
            return Some(HoveredLink {
                row: hit.row,
                start_col,
                end_col,
                target: LinkTarget::new(&uri, LinkSource::Hyperlink),
            });
        }
        let url = url_at(&LineText::from_line(line), hit.col)?;
        Some(HoveredLink {
            row: hit.row,
            start_col: url.start_col,
            end_col: url.end_col,
            target: LinkTarget::new(&url.text, LinkSource::Text),
        })
    }

    /// Opens a link the user clicked: directly when what is on screen is the target, after
    /// showing the URL otherwise; anything but http(s) only shows it.
    pub(super) fn activate_link(
        &mut self,
        target: LinkTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match target.openable_url() {
            Some(url) if !target.needs_confirmation() => cx.open_url(url),
            _ => self.show_prompt(Prompt::Link(target), true, window, cx),
        }
    }
}

/// First and last cell of the run block around `col` that carries `uri`.
fn hyperlink_extent(line: &Line, uri: &str, col: u16) -> (u16, u16) {
    let runs: Vec<&StyledRun> = line
        .runs
        .iter()
        .filter(|run| run.hyperlink.as_deref() == Some(uri))
        .collect();
    let Some(index) = runs
        .iter()
        .position(|run| run.col <= col && col < run.col.saturating_add(run.cells))
    else {
        return (col, col);
    };
    let adjacent = |a: &StyledRun, b: &StyledRun| a.col.saturating_add(a.cells) == b.col;
    let mut start = index;
    while start > 0 && adjacent(runs[start - 1], runs[start]) {
        start -= 1;
    }
    let mut end = index;
    while end + 1 < runs.len() && adjacent(runs[end], runs[end + 1]) {
        end += 1;
    }
    let last = runs[end].col.saturating_add(runs[end].cells.max(1) - 1);
    (runs[start].col, last)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{line, run};
    use std::sync::Arc;

    #[test]
    fn hyperlink_extent_spans_adjacent_runs_of_one_link() {
        let link: Arc<str> = Arc::from("https://example.com");
        let mut a = run(4, "exa");
        a.hyperlink = Some(link.clone());
        let mut b = run(7, "mple");
        b.hyperlink = Some(link.clone());
        b.attrs.bold = true;
        let mut other = run(13, "x");
        other.hyperlink = Some(link);
        let line = line(vec![run(0, "see "), a, b, run(11, "  "), other]);
        assert_eq!(hyperlink_extent(&line, "https://example.com", 8), (4, 10));
        assert_eq!(hyperlink_extent(&line, "https://example.com", 13), (13, 13));
    }
}
