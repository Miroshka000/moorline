use std::ffi::OsString;

/// The flag the bridge passes when it starts the app without a window.
pub const HEADLESS_AGENT_FLAG: &str = "--headless-agent";

/// How this process runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchMode {
    /// The window.
    Gui,
    /// `--headless-agent`: no window, serves the agent bridge, approvals and prompts refuse.
    HeadlessAgent,
}

/// The command line as the app understands it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchArgs {
    pub mode: LaunchMode,
    /// Arguments the app does not know (the OS adds some, e.g. on file open): logged, not fatal.
    pub ignored: Vec<String>,
}

/// Reads the command line without the program name.
pub fn parse_launch_args(args: impl IntoIterator<Item = OsString>) -> LaunchArgs {
    let mut parsed = LaunchArgs {
        mode: LaunchMode::Gui,
        ignored: Vec::new(),
    };
    for arg in args {
        if arg.to_str() == Some(HEADLESS_AGENT_FLAG) {
            parsed.mode = LaunchMode::HeadlessAgent;
        } else {
            parsed.ignored.push(arg.to_string_lossy().into_owned());
        }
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
}
