//! Files dropped on the terminal: a remote terminal asks the app to upload them into the
//! shell's directory; a local one types their paths, quoted for the shell it runs, so a file
//! name cannot run anything when Enter is pressed, and tells the app it did.

use super::{DropTarget, TerminalEvent, TerminalSource, TerminalView};
use crate::paste::PasteText;
use gpui::{Context, ExternalPaths, Window};
use moorline_api::shell::quote_posix;
use std::path::{Path, PathBuf};

/// Characters PowerShell reads as a single quote; inside a single-quoted string each is doubled.
const POWERSHELL_QUOTES: [char; 5] = ['\'', '\u{2018}', '\u{2019}', '\u{201A}', '\u{201B}'];
/// Characters cmd expands even inside double quotes.
const CMD_EXPANDS: [char; 3] = ['%', '!', '"'];

/// How the local shell reads a quoted word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LocalShell {
    Posix,
    PowerShell,
    Cmd,
}

impl LocalShell {
    /// The shell `program` runs; without one, the default: PowerShell on Windows, the login
    /// shell elsewhere.
    fn of(program: Option<&str>) -> Self {
        if !cfg!(windows) {
            return Self::Posix;
        }
        match program.and_then(program_name).as_deref() {
            Some("cmd") => Self::Cmd,
            Some("bash" | "sh" | "zsh" | "fish" | "wsl" | "dash" | "ksh") => Self::Posix,
            _ => Self::PowerShell,
        }
    }

    /// `path` as one literal word, or `None` when this shell cannot take it safely.
    fn quote(self, path: &str) -> Option<String> {
        if path.contains('\0') {
            return None;
        }
        match self {
            Self::Posix => quote_posix(path).ok(),
            Self::PowerShell => {
                let mut quoted = String::from("'");
                for c in path.chars() {
                    if POWERSHELL_QUOTES.contains(&c) {
                        quoted.push(c);
                    }
                    quoted.push(c);
                }
                quoted.push('\'');
                Some(quoted)
            }
            Self::Cmd => (!path.contains(CMD_EXPANDS)).then(|| format!("\"{path}\"")),
        }
    }
}

/// File stem of the program a command line starts (`"C:\Program Files\…\bash.exe" -l`).
fn program_name(command_line: &str) -> Option<String> {
    let command_line = command_line.trim_start();
    let first = match command_line.strip_prefix('"') {
        Some(rest) => rest.split('"').next()?,
        None => command_line.split_whitespace().next()?,
    };
    let stem = Path::new(first).file_stem()?;
    Some(stem.to_string_lossy().to_lowercase())
}

impl TerminalView {
    pub(super) fn on_drop_files(
        &mut self,
        dropped: &ExternalPaths,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let paths: Vec<PathBuf> = dropped.paths().to_vec();
        if paths.is_empty() {
            return;
        }
        window.focus(&self.focus_handle, cx);
        let cwd = self.cwd.clone();
        let target = match (&self.source, self.session()) {
            (TerminalSource::Host(_), Some(session)) => DropTarget::Remote { session, cwd },
            (TerminalSource::Host(_), None) => {
                tracing::debug!("files dropped on a terminal that is not connected");
                return;
            }
            (TerminalSource::Local { .. }, _) if !self.state.is_running() => {
                tracing::debug!("files dropped on a local terminal whose shell has ended");
                return;
            }
            (TerminalSource::Local { program, .. }, _) => {
                let shell = LocalShell::of(program.as_deref());
                let text = PasteText::new(&quote_paths(shell, &paths));
                self.write_paste(&text, cx);
                DropTarget::Local { cwd }
            }
        };
        cx.emit(TerminalEvent::FilesDropped { paths, target });
    }
}

/// Paths quoted for `shell` and joined by spaces, with a trailing space for typing on. A path
/// the shell cannot take safely is left out.
fn quote_paths(shell: LocalShell, paths: &[PathBuf]) -> String {
    let mut out = String::new();
    for path in paths {
        match shell.quote(&path.to_string_lossy()) {
            Some(quoted) => {
                out.push_str(&quoted);
                out.push(' ');
            }
            None => tracing::debug!("a dropped path cannot be quoted for the local shell"),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn posix_paths_are_single_quoted() {
        let paths = [PathBuf::from("a b.txt"), PathBuf::from("it's $(x)")];
        assert_eq!(
            quote_paths(LocalShell::Posix, &paths),
            "'a b.txt' 'it'\\''s $(x)' "
        );
    }

    #[test]
    fn powershell_takes_every_quote_character_literally() {
        let shell = LocalShell::PowerShell;
        assert_eq!(
            shell.quote("C:\\a $(calc).txt").as_deref(),
            Some("'C:\\a $(calc).txt'")
        );
        assert_eq!(
            shell.quote("x\u{2019};calc;\u{2019}y").as_deref(),
            Some("'x\u{2019}\u{2019};calc;\u{2019}\u{2019}y'")
        );
        assert_eq!(shell.quote("it's").as_deref(), Some("'it''s'"));
    }

    #[test]
    fn cmd_refuses_what_it_would_expand() {
        let shell = LocalShell::Cmd;
        assert_eq!(
            shell.quote("C:\\a&b.txt").as_deref(),
            Some("\"C:\\a&b.txt\"")
        );
        assert_eq!(shell.quote("C:\\%PATH%.txt"), None);
        assert_eq!(shell.quote("C:\\x!y!.txt"), None);
    }

    #[test]
    fn the_program_names_the_shell() {
        if cfg!(windows) {
            assert_eq!(LocalShell::of(None), LocalShell::PowerShell);
            assert_eq!(
                LocalShell::of(Some("C:\\Windows\\System32\\cmd.exe /k")),
                LocalShell::Cmd
            );
            assert_eq!(
                LocalShell::of(Some("\"C:\\Program Files\\Git\\bin\\bash.exe\" --login")),
                LocalShell::Posix
            );
            assert_eq!(LocalShell::of(Some("pwsh -NoLogo")), LocalShell::PowerShell);
        } else {
            assert_eq!(LocalShell::of(Some("cmd")), LocalShell::Posix);
        }
    }
}
