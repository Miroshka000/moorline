//! When a profile applies: regexes on the command and on the window title. A command is also
//! tried without what usually wraps a program (`sudo -u root`, `env X=1`, `nice -n 10`,
//! `/usr/bin/`), so `^nano\b` matches `sudo nano /etc/hosts`.

use super::error::ProfileError;
use moorline_api::term::TuiMatcher;
use regex::{Regex, RegexBuilder};

/// Compiled-size limit for a profile's pattern.
const REGEX_SIZE_LIMIT: usize = 1 << 20;
/// Programs that run the program after them, with their options that take the next word as a
/// value (`sudo -u root`). Other options are single words (`-E`, `-c3`, `--user=root`, `-10`).
const WRAPPERS: [(&str, &[&str]); 11] = [
    (
        "sudo",
        &[
            "-u", "-g", "-C", "-D", "-h", "-p", "-r", "-R", "-t", "-T", "-U", "--user", "--group",
            "--chdir", "--host", "--prompt",
        ],
    ),
    ("doas", &["-u", "-C"]),
    (
        "env",
        &[
            "-u",
            "-C",
            "-S",
            "-P",
            "--unset",
            "--chdir",
            "--split-string",
        ],
    ),
    ("exec", &["-a"]),
    ("command", &[]),
    ("nohup", &[]),
    ("time", &["-f", "-o", "--format", "--output"]),
    ("nice", &["-n", "--adjustment"]),
    ("ionice", &["-c", "-n", "--class", "--classdata"]),
    (
        "stdbuf",
        &["-i", "-o", "-e", "--input", "--output", "--error"],
    ),
    ("busybox", &[]),
];

#[derive(Debug)]
pub(super) struct Matcher {
    command: Option<Regex>,
    title: Option<Regex>,
    source: TuiMatcher,
}

impl Matcher {
    pub(super) fn new(source: TuiMatcher) -> Result<Self, ProfileError> {
        if source.command.is_none() && source.title.is_none() {
            return Err(ProfileError::EmptyMatcher);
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

fn compile(pattern: Option<&str>, field: &'static str) -> Result<Option<Regex>, ProfileError> {
    let Some(pattern) = pattern else {
        return Ok(None);
    };
    RegexBuilder::new(pattern)
        .size_limit(REGEX_SIZE_LIMIT)
        .build()
        .map(Some)
        .map_err(|source| ProfileError::Regex { field, source })
}

/// `command` from its real program on, with the program's directory dropped.
pub(super) fn program_line(command: &str) -> String {
    let mut words = command.split_whitespace().peekable();
    while let Some(word) = words.peek().copied() {
        if is_assignment(word) {
            words.next();
            continue;
        }
        let Some((_, value_options)) = WRAPPERS
            .iter()
            .find(|(wrapper, _)| *wrapper == basename(word))
        else {
            break;
        };
        words.next();
        while let Some(option) = words.next_if(|word| word.starts_with('-')) {
            if value_options.contains(&option) {
                words.next();
            }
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
mod tests;
