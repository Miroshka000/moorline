//! What to start: the program (by default the user's shell), its folder and environment.

use super::command_line::split_command_line;
use moorline_api::ssh::PtyRequest;
use moorline_api::{KError, KResult};
use portable_pty::{CommandBuilder, PtySize};
use std::path::{Path, PathBuf};

/// `TERM` when the request names none.
const DEFAULT_TERM: &str = "xterm-256color";
/// `TERM_PROGRAM` of every local shell.
const TERM_PROGRAM: &str = "Moorline";
/// Markers of other terminals and multiplexers that Moorline may have been started from: a
/// shell that sees them assumes features of that terminal.
const FOREIGN_TERMINAL_VARS: [&str; 12] = [
    "TMUX",
    "TMUX_PANE",
    "STY",
    "WT_SESSION",
    "WT_PROFILE_ID",
    "KITTY_WINDOW_ID",
    "ITERM_SESSION_ID",
    "WEZTERM_PANE",
    "WEZTERM_UNIX_SOCKET",
    "VTE_VERSION",
    "TERMINAL_EMULATOR",
    "ALACRITTY_WINDOW_ID",
];

/// A process ready to start in a pty.
pub(super) struct Launch {
    pub(super) command: CommandBuilder,
    /// Program name for messages (never its arguments: they may hold secrets).
    pub(super) name: String,
    pub(super) size: PtySize,
}

/// Blocking: looks at the file system.
pub(super) fn launch(
    pty: &PtyRequest,
    program: Option<&str>,
    cwd: Option<&str>,
) -> KResult<Launch> {
    let mut command = match program {
        None => default_shell(),
        Some(program) => program_command(program)?,
    };
    let name = command.get_argv().first().map_or_else(
        || "shell".to_owned(),
        |arg| arg.to_string_lossy().into_owned(),
    );
    command.cwd(working_dir(cwd)?);
    set_env(&mut command, pty)?;
    let size = PtySize {
        rows: pty.rows.max(1),
        cols: pty.cols.max(1),
        pixel_width: pty.pixel_width,
        pixel_height: pty.pixel_height,
    };
    Ok(Launch {
        command,
        name,
        size,
    })
}

/// A path to an existing file runs as is (it may contain spaces); anything else is a command
/// line split like a shell would.
fn program_command(program: &str) -> KResult<CommandBuilder> {
    if Path::new(program).is_file() {
        return Ok(CommandBuilder::new(program));
    }
    let argv = split_command_line(program, cfg!(unix))
        .map_err(|error| KError::Invalid(format!("program: {error}")))?;
    if argv.is_empty() {
        return Err(KError::Invalid("program is empty".to_owned()));
    }
    Ok(CommandBuilder::from_argv(
        argv.into_iter().map(Into::into).collect(),
    ))
}

#[cfg(windows)]
fn default_shell() -> CommandBuilder {
    for shell in ["pwsh.exe", "powershell.exe"] {
        if let Some(path) = find_in_path(shell) {
            let mut command = CommandBuilder::new(path);
            command.arg("-NoLogo");
            return command;
        }
    }
    CommandBuilder::new_default_prog()
}

/// The user's login shell (`$SHELL`, else the password database).
#[cfg(not(windows))]
fn default_shell() -> CommandBuilder {
    CommandBuilder::new_default_prog()
}

#[cfg(windows)]
fn find_in_path(program: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(program))
        .find(|candidate| candidate.is_file())
}

/// `cwd`, with `~` for the home folder; the home folder when there is none.
fn working_dir(cwd: Option<&str>) -> KResult<PathBuf> {
    let home = dirs::home_dir();
    let Some(cwd) = cwd.filter(|cwd| !cwd.is_empty()) else {
        return Ok(home.unwrap_or_else(|| PathBuf::from(".")));
    };
    let dir = match (cwd.strip_prefix('~'), &home) {
        (Some(""), Some(home)) => home.clone(),
        (Some(rest), Some(home)) if rest.starts_with(['/', '\\']) => home.join(&rest[1..]),
        _ => PathBuf::from(cwd),
    };
    if dir.is_dir() {
        Ok(dir)
    } else {
        Err(KError::NotFound(format!("folder {}", dir.display())))
    }
}

fn set_env(command: &mut CommandBuilder, pty: &PtyRequest) -> KResult<()> {
    for name in FOREIGN_TERMINAL_VARS {
        command.env_remove(name);
    }
    let term = if pty.term.is_empty() {
        DEFAULT_TERM
    } else {
        pty.term.as_str()
    };
    command.env("TERM", term);
    command.env("COLORTERM", "truecolor");
    command.env("TERM_PROGRAM", TERM_PROGRAM);
    command.env("TERM_PROGRAM_VERSION", env!("CARGO_PKG_VERSION"));
    for (name, value) in &pty.env {
        let bad_name = name.is_empty() || name.contains(['=', '\0']);
        if bad_name || value.contains('\0') {
            return Err(KError::Invalid(format!("environment variable `{name}`")));
        }
        command.env(name, value);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_checks_its_inputs() {
        let pty = PtyRequest {
            term: String::new(),
            cols: 0,
            rows: 0,
            pixel_width: 0,
            pixel_height: 0,
            env: [("A=B".to_owned(), "x".to_owned())].into(),
        };
        assert!(matches!(launch(&pty, None, None), Err(KError::Invalid(_))));
        let pty = PtyRequest {
            env: Default::default(),
            ..pty
        };
        let missing = launch(&pty, None, Some("/no/such/folder/for/moorline"));
        assert!(matches!(missing, Err(KError::NotFound(_))));
        assert!(matches!(
            launch(&pty, Some("   "), None),
            Err(KError::Invalid(_))
        ));
        let ready = launch(&pty, None, Some("~")).unwrap();
        assert_eq!((ready.size.rows, ready.size.cols), (1, 1));
    }
}
