use std::ffi::OsString;

/// The flag the bridge passes when it starts the app without a window.
pub const HEADLESS_AGENT_FLAG: &str = "--headless-agent";

/// The `--help` text.
pub const USAGE: &str = "\
Usage: moorline [--headless-agent]

Opens the Moorline window.

Options:
  --headless-agent  serve the agent bridge without a window (moorline-mcp starts this)
  --version         print the version
  --help            print this help";

/// How this process runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchMode {
    /// The window.
    Gui,
    /// `--headless-agent`: no window, serves the agent bridge, approvals and prompts refuse.
    HeadlessAgent,
    /// `--version` / `-V`: prints the version and exits.
    Version,
    /// `--help` / `-h`: prints [`USAGE`] and exits.
    Help,
}

/// The command line as the app understands it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchArgs {
    pub mode: LaunchMode,
    /// Arguments the app does not know (the OS adds some, e.g. on file open): logged, not fatal.
    pub ignored: Vec<String>,
}

/// Reads the command line without the program name. `--help` and `--version` win over the rest,
/// so they never open a window or start the headless host.
pub fn parse_launch_args(args: impl IntoIterator<Item = OsString>) -> LaunchArgs {
    let mut parsed = LaunchArgs {
        mode: LaunchMode::Gui,
        ignored: Vec::new(),
    };
    let mut print = None;
    for arg in args {
        match arg.to_str() {
            Some(HEADLESS_AGENT_FLAG) => parsed.mode = LaunchMode::HeadlessAgent,
            Some("--help" | "-h") => print = print.or(Some(LaunchMode::Help)),
            Some("--version" | "-V") => print = print.or(Some(LaunchMode::Version)),
            _ => parsed.ignored.push(arg.to_string_lossy().into_owned()),
        }
    }
    if let Some(mode) = print {
        parsed.mode = mode;
    }
    parsed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> LaunchArgs {
        parse_launch_args(args.iter().map(OsString::from))
    }

    #[test]
    fn no_arguments_open_the_window() {
        assert_eq!(parse(&[]).mode, LaunchMode::Gui);
    }

    #[test]
    fn the_bridge_flag_runs_headless() {
        assert_eq!(parse(&["--headless-agent"]).mode, LaunchMode::HeadlessAgent);
    }

    #[test]
    fn unknown_arguments_are_kept_aside() {
        let args = parse(&["--headless", "-psn_0_1"]);
        assert_eq!(args.mode, LaunchMode::Gui);
        assert_eq!(args.ignored, ["--headless", "-psn_0_1"]);
    }

    #[test]
    fn version_and_help_never_open_the_window() {
        assert_eq!(parse(&["--version"]).mode, LaunchMode::Version);
        assert_eq!(parse(&["-V"]).mode, LaunchMode::Version);
        assert_eq!(parse(&["--help"]).mode, LaunchMode::Help);
        assert_eq!(parse(&["-h"]).mode, LaunchMode::Help);
        assert_eq!(
            parse(&["--headless-agent", "--version"]).mode,
            LaunchMode::Version
        );
        assert_eq!(parse(&["--help", "--version"]).mode, LaunchMode::Help);
    }
}
