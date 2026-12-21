//! What the logs panel shows, from what the user typed, and how it is read: journals by
//! `journalctl` with every word quoted, files over SFTP with the tail cut here.

use moorline_api::KResult;
use moorline_api::shell::{RemotePath, SystemdUnit, command_line};

/// Lines the panel shows.
pub const TAIL_LINES: usize = 200;
/// Bytes read from the end of a file: enough for [`TAIL_LINES`] ordinary lines.
pub const TAIL_BYTES: u64 = 256 * 1024;

/// A log the panel can show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogSource {
    /// The whole system journal (nothing typed).
    Journal,
    /// The journal of one unit (`nginx.service`).
    Unit(SystemdUnit),
    /// A file on the host (`/var/log/syslog`), read over SFTP.
    File(RemotePath),
}

impl LogSource {
    /// Reads what the user typed: nothing is the journal, an absolute path a file, anything
    /// else a unit; `Invalid` when it is neither a path nor a unit name.
    pub fn parse(typed: &str) -> KResult<Self> {
        let typed = typed.trim();
        if typed.is_empty() {
            return Ok(Self::Journal);
        }
        if typed.starts_with('/') {
            return RemotePath::new(typed).map(Self::File);
        }
        SystemdUnit::new(typed).map(Self::Unit)
    }

    /// The `journalctl` command line for a journal; `None` for a file. A unit is the value of
    /// `-u` (a validated name never starts with `-`); every word is quoted.
    pub fn command(&self) -> Option<KResult<String>> {
        let lines = TAIL_LINES.to_string();
        let base = [
            "journalctl",
            "--no-pager",
            "-o",
            "short-iso",
            "-n",
            lines.as_str(),
        ];
        match self {
            Self::Journal => Some(command_line(base)),
            Self::Unit(unit) => Some(command_line(base.into_iter().chain(["-u", unit.as_str()]))),
            Self::File(_) => None,
        }
    }
}

/// The last [`TAIL_LINES`] lines of `bytes`, the end of a file read from `offset`: a line cut
/// by the start of the read is dropped.
pub fn tail_lines(bytes: &[u8], offset: u64) -> String {
    let text = String::from_utf8_lossy(bytes);
    let whole = if offset > 0 {
        text.split_once('\n').map_or("", |(_, rest)| rest)
    } else {
        &text
    };
    let lines: Vec<&str> = whole.lines().collect();
    let start = lines.len().saturating_sub(TAIL_LINES);
    lines[start..].join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::test_corpus;

    #[test]
    fn what_was_typed_picks_the_source() {
        assert_eq!(LogSource::parse("  ").ok(), Some(LogSource::Journal));
        assert!(matches!(
            LogSource::parse("nginx.service"),
            Ok(LogSource::Unit(_))
        ));
        assert!(matches!(
            LogSource::parse("/var/log/syslog"),
            Ok(LogSource::File(_))
        ));
        assert!(LogSource::parse("nginx; reboot").is_err());
    }

    #[test]
    fn a_unit_is_one_quoted_word_after_the_options() {
        let source = LogSource::parse("nginx.service").unwrap();
        let command = source.command().unwrap().unwrap();
        assert_eq!(
            command,
            "'journalctl' '--no-pager' '-o' 'short-iso' '-n' '200' '-u' 'nginx.service'"
        );
        assert!(LogSource::parse("/var/log/x").unwrap().command().is_none());
    }

    #[test]
    fn injections_never_become_a_unit() {
        for input in test_corpus::all() {
            if let Ok(LogSource::Unit(unit)) = LogSource::parse(input) {
                let command = LogSource::Unit(unit).command().unwrap().unwrap();
                assert!(command.ends_with('\''), "{input:?} -> {command}");
            }
        }
    }

    #[test]
    fn the_tail_drops_a_cut_first_line_and_keeps_the_last_lines() {
        assert_eq!(tail_lines(b"one\ntwo\nthree\n", 0), "one\ntwo\nthree");
        assert_eq!(tail_lines(b"ne\ntwo\nthree", 10), "two\nthree");
        let many: String = (0..500).map(|n| format!("line {n}\n")).collect();
        let tail = tail_lines(many.as_bytes(), 0);
        assert_eq!(tail.lines().count(), TAIL_LINES);
        assert!(tail.ends_with("line 499"));
    }
}
