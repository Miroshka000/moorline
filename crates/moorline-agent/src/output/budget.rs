//! Keeping tool results within their byte budget (`agent::tools::limits`).

use moorline_api::ssh::ExecOutput;

/// Line put where the middle of an output was cut out.
const CUT_MARK: &str = "\n…\n";

/// The largest char boundary of `text` at or before `index`.
pub fn floor_boundary(text: &str, index: usize) -> usize {
    let mut index = index.min(text.len());
    while !text.is_char_boundary(index) {
        index -= 1;
    }
    index
}

/// The smallest char boundary of `text` at or after `index`.
pub fn ceil_boundary(text: &str, index: usize) -> usize {
    let mut index = index.min(text.len());
    while !text.is_char_boundary(index) {
        index += 1;
    }
    index
}

/// `text` within `budget` bytes, keeping its head and its tail around a `…` line; `true` when
/// something was cut.
pub fn head_and_tail(text: &str, budget: usize) -> (String, bool) {
    if text.len() <= budget {
        return (text.to_owned(), false);
    }
    let room = budget.saturating_sub(CUT_MARK.len());
    let head = floor_boundary(text, room / 2);
    let tail = ceil_boundary(text, text.len() - (room - room / 2));
    (
        format!("{}{CUT_MARK}{}", &text[..head], &text[tail..]),
        true,
    )
}

/// stdout and stderr of `output` within `budget` bytes together. A stream shorter than half the
/// budget leaves the rest to the other one.
pub fn fit_output(mut output: ExecOutput, budget: usize) -> ExecOutput {
    let (out_len, err_len) = (output.stdout.len(), output.stderr.len());
    if out_len + err_len <= budget {
        return output;
    }
    let half = budget / 2;
    let err_room = if out_len < half {
        budget - out_len
    } else {
        err_len.min(half)
    };
    let out_room = budget - err_room;
    let (stdout, cut_out) = head_and_tail(&output.stdout, out_room);
    let (stderr, cut_err) = head_and_tail(&output.stderr, err_room);
    output.stdout = stdout;
    output.stderr = stderr;
    output.truncated |= cut_out || cut_err;
    output
}

/// The last `count` of `lines` that fit in `budget` bytes, oldest first, joined with `\n`;
/// `true` when older lines were left out.
pub fn last_lines(lines: &[String], count: usize, budget: usize) -> (String, bool) {
    let mut kept: Vec<&str> = Vec::new();
    let mut size = 0;
    let mut cut_line = false;
    for line in lines.iter().rev().take(count) {
        let added = line.len() + usize::from(!kept.is_empty());
        if size + added > budget {
            if kept.is_empty() {
                // A single line longer than the budget: keep its end.
                let start = ceil_boundary(line, line.len() - budget.min(line.len()));
                kept.push(&line[start..]);
                cut_line = true;
            }
            break;
        }
        size += added;
        kept.push(line);
    }
    let dropped = cut_line || kept.len() < lines.len();
    kept.reverse();
    (kept.join("\n"), dropped)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn output(stdout: &str, stderr: &str) -> ExecOutput {
        ExecOutput {
            exit_code: Some(0),
            signal: None,
            stdout: stdout.to_owned(),
            stderr: stderr.to_owned(),
            truncated: false,
            duration_ms: 1,
        }
    }

    #[test]
    fn head_and_tail_keep_both_ends_on_char_boundaries() {
        let text = format!("{}{}", "а".repeat(100), "z".repeat(100));
        let (cut, truncated) = head_and_tail(&text, 64);
        assert!(truncated && cut.len() <= 64, "{}", cut.len());
        assert!(cut.starts_with('а') && cut.ends_with('z') && cut.contains('…'));
        assert_eq!(head_and_tail("short", 64), ("short".to_owned(), false));
    }

    #[test]
    fn a_quiet_stream_leaves_its_share_to_the_other() {
        let fitted = fit_output(output(&"o".repeat(100), "err"), 50);
        assert_eq!(fitted.stderr, "err");
        assert!(fitted.truncated && fitted.stdout.len() <= 47);
        let both = fit_output(output(&"o".repeat(100), &"e".repeat(100)), 50);
        assert!(both.stdout.len() <= 25 && both.stderr.len() <= 25);
        let small = fit_output(output("a", "b"), 50);
        assert!(!small.truncated);
    }

    #[test]
    fn last_lines_respect_count_and_budget() {
        let lines: Vec<String> = (1..=10).map(|n| format!("line {n}")).collect();
        assert_eq!(
            last_lines(&lines, 2, 1000),
            ("line 9\nline 10".to_owned(), true)
        );
        assert_eq!(last_lines(&lines, 100, 14).0, "line 9\nline 10");
        assert_eq!(last_lines(&lines, 100, 13).0, "line 10");
        assert_eq!(
            last_lines(&lines[..1], 5, 100),
            ("line 1".to_owned(), false)
        );
        let long = vec!["x".repeat(50)];
        assert_eq!(last_lines(&long, 1, 10), ("x".repeat(10), true));
    }
}
