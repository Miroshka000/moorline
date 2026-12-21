//! Command lines read off the screen: what was typed between the OSC 133 markers, and, without
//! shell integration, the command on the prompt line before a full-screen app took over.

use super::text::{Point, text_between, with_line};
use super::viewport::live_top;
use wezterm_term::{Line, Screen, StableRowIndex, Terminal};

/// Longest command text kept.
const MAX_COMMAND_CHARS: usize = 4096;
/// Rows looked at above the cursor for the command of a full-screen app.
const GUESS_ROWS: isize = 8;
/// What ends a prompt; the command is what follows the last of them on the line.
const PROMPT_ENDS: [&str; 8] = ["$ ", "# ", "% ", "> ", "❯ ", "➜ ", "λ ", "» "];

pub(super) fn cursor_point(term: &Terminal) -> Point {
    let cursor = term.cursor_pos();
    Point {
        row: live_top(term.screen()).saturating_add(isize::try_from(cursor.y).unwrap_or(0)),
        col: cursor.x,
    }
}

/// What was typed from `input` up to the cell before `cursor`.
pub(super) fn typed_command(term: &mut Terminal, input: Point, cursor: Point) -> Option<String> {
    let end = match cursor.col {
        0 => Point {
            row: cursor.row - 1,
            col: usize::MAX,
        },
        col => Point {
            row: cursor.row,
            col: col - 1,
        },
    };
    if end < input {
        return None;
    }
    clean_command(&text_between(term.screen_mut(), input, end))
}

/// Before a switch to the alternate screen: the command on the last non-blank row at or above
/// the cursor (with the rows that wrap into it), without its prompt. Looks at a few rows only:
/// the output stream decides how often this runs.
pub(super) fn guess_command(term: &mut Terminal) -> Option<String> {
    let cursor = cursor_point(term).row;
    let screen = term.screen_mut();
    let lowest = cursor.saturating_sub(GUESS_ROWS);
    let blank = |screen: &mut Screen, row| with_line(screen, row, Line::is_whitespace);
    let mut end = cursor;
    while end > lowest && blank(screen, end).unwrap_or(true) {
        end -= 1;
    }
    let wraps_into = |screen: &mut Screen, row: StableRowIndex| {
        with_line(screen, row - 1, Line::last_cell_was_wrapped).unwrap_or(false)
    };
    let mut start = end;
    while start > lowest && wraps_into(screen, start) {
        start -= 1;
    }
    let start = Point { row: start, col: 0 };
    let end = Point {
        row: end,
        col: usize::MAX,
    };
    strip_prompt(&text_between(screen, start, end))
}

fn strip_prompt(line: &str) -> Option<String> {
    let cut = PROMPT_ENDS
        .iter()
        .filter_map(|end| line.rfind(end).map(|at| at + end.len()))
        .max()
        .unwrap_or(0);
    clean_command(&line[cut..])
}

fn clean_command(text: &str) -> Option<String> {
    let command = text.trim();
    (!command.is_empty()).then(|| command.chars().take(MAX_COMMAND_CHARS).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompts_are_stripped_from_guessed_commands() {
        let strip = |line: &str| strip_prompt(line);
        assert_eq!(
            strip("tester@target-a:~$ nano /etc/hosts").as_deref(),
            Some("nano /etc/hosts")
        );
        assert_eq!(
            strip("root@box:/srv# sudo -E vim x").as_deref(),
            Some("sudo -E vim x")
        );
        assert_eq!(strip("PS C:\\Users\\me> nvim .").as_deref(), Some("nvim ."));
        assert_eq!(strip("╰─❯ htop").as_deref(), Some("htop"));
        assert_eq!(strip("less README").as_deref(), Some("less README"));
        assert_eq!(strip("user@host:~$   "), None);
    }
}
