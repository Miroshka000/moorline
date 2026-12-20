//! When a profile applies: regexes on the command and on the window title. A command is also
//! tried without what usually wraps a program (`sudo -u root`, `env X=1`, `/usr/bin/`), so
//! `^nano\b` matches `sudo nano /etc/hosts`.

use moorline_api::term::TuiMatcher;
use regex::{Regex, RegexBuilder};

/// Compiled-size limit for a profile's pattern.
const REGEX_SIZE_LIMIT: usize = 1 << 20;
/// Words in front of the real program.
const WRAPPERS: [&str; 9] = [
    "sudo", "doas", "env", "exec", "command", "nohup", "time", "nice", "busybox",
];
/// Options of those wrappers that take a value (`sudo -u root`).
const VALUE_OPTIONS: [&str; 10] = ["-u", "-g", "-C", "-D", "-h", "-p", "-r", "-t", "-U", "-T"];

#[derive(Debug)]
pub(super) struct Matcher {
    command: Option<Regex>,
    title: Option<Regex>,
    source: TuiMatcher,
}

impl Matcher {
    pub(super) fn new(source: TuiMatcher) -> Result<Self, String> {
        if source.command.is_none() && source.title.is_none() {
            return Err("matcher needs `command` or `title`".to_owned());
        }
        Ok(Self {
            command: compile(source.command.as_deref(), "command")?,
            title: compile(source.title.as_deref(), "title")?,
            source,
        })
    }

    pub(super) fn source(&self) -> &TuiMatcher {
        &self.source
    }

    pub(super) fn applies(&self, alt_screen: bool) -> bool {
        alt_screen || !self.source.alt_screen_only
    }

    pub(super) fn matches_command(&self, command: &str) -> bool {
        self.command
            .as_ref()
            .is_some_and(|re| re.is_match(command) || re.is_match(&program_line(command)))
    }

    pub(super) fn matches_title(&self, title: &str) -> bool {
        !title.is_empty() && self.title.as_ref().is_some_and(|re| re.is_match(title))
    }
}

fn compile(pattern: Option<&str>, field: &str) -> Result<Option<Regex>, String> {
    let Some(pattern) = pattern else {
        return Ok(None);
    };
    RegexBuilder::new(pattern)
        .size_limit(REGEX_SIZE_LIMIT)
        .build()
        .map(Some)
        .map_err(|error| format!("`{field}` is not a valid regex: {error}"))
}

/// `command` from its real program on, with the program's directory dropped.
pub(super) fn program_line(command: &str) -> String {
    let mut words = command.split_whitespace().peekable();
    while let Some(word) = words.peek().copied() {
        if is_assignment(word) {
            words.next();
        } else if WRAPPERS.contains(&basename(word)) {
            words.next();
            while let Some(option) = words.next_if(|word| word.starts_with('-')) {
                if VALUE_OPTIONS.contains(&option) {
                    words.next();
                }
            }
        } else {
            break;
        }
    }
    let mut line: Vec<&str> = words.collect();
    if let Some(program) = line.first_mut() {
        *program = basename(program);
    }
    line.join(" ")
}

fn basename(word: &str) -> &str {
    word.rsplit(['/', '\\']).next().unwrap_or(word)
}

/// `NAME=value`, as a shell puts it before a command.
fn is_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        let mut chars = name.chars();
        chars
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrappers_and_directories_fall_away() {
        assert_eq!(program_line("sudo nano /etc/hosts"), "nano /etc/hosts");
        assert_eq!(program_line("sudo -u root -E vim x"), "vim x");
        assert_eq!(
            program_line("LANG=C env TERM=xterm /usr/bin/htop -d 5"),
            "htop -d 5"
        );
        assert_eq!(program_line("C:\\Tools\\nvim.exe ."), "nvim.exe .");
        assert_eq!(
            program_line("busybox vi /etc/os-release"),
            "vi /etc/os-release"
        );
        assert_eq!(program_line("sudo"), "");
        let matcher = Matcher::new(TuiMatcher {
            command: Some(r"^nano\b".into()),
            title: None,
            alt_screen_only: true,
        })
        .unwrap();
        assert!(matcher.matches_command("sudo nano /etc/hosts"));
        assert!(!matcher.matches_command("nanoc"));
        assert!(
            !matcher.matches_title("nano"),
            "no title regex, no title match"
        );
        assert!(!matcher.applies(false));
    }

    #[test]
    fn a_matcher_needs_a_valid_pattern() {
        let matcher = |command: Option<&str>| {
            Matcher::new(TuiMatcher {
                command: command.map(str::to_owned),
                title: None,
                alt_screen_only: true,
            })
        };
        assert!(matcher(None).is_err());
        assert!(matcher(Some("(")).is_err());
    }
}
