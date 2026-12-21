//! [`BridgeConfig`] and the bridge's command line.

use crate::app_path::default_config_dir;
use crate::ipc::IpcEndpoint;
use moorline_api::KResult;
use std::ffi::OsString;
use std::path::PathBuf;

/// How the bridge finds the app.
#[derive(Debug, Clone)]
pub struct BridgeConfig {
    /// `<config>/moorline`: `agent.token` and `app_path` are read from here.
    pub config_dir: PathBuf,
    /// Where the app listens.
    pub endpoint: IpcEndpoint,
    /// Start `moorline --headless-agent` (from `app_path`) when a tool call finds no app.
    pub launch_app: bool,
}

impl BridgeConfig {
    /// This user's config directory and endpoint; the app is started when a call needs it.
    pub fn for_current_user() -> KResult<Self> {
        Ok(Self {
            config_dir: default_config_dir()?,
            endpoint: IpcEndpoint::for_current_user()?,
            launch_app: true,
        })
    }
}

/// What the command line asks for.
#[derive(Debug)]
pub enum Command {
    Serve(BridgeConfig),
    Version,
    Help,
}

/// The `--help` text.
pub const USAGE: &str = "\
Usage: moorline-mcp [--config-dir DIR] [--endpoint NAME] [--no-launch]

Serves Moorline's agent tools over MCP on stdin/stdout for Claude Desktop and Claude Code.

  --config-dir DIR  where agent.token and app_path are (default: <config>/moorline)
  --endpoint NAME   the app's socket path or pipe name (default: this user's)
  --no-launch       never start `moorline --headless-agent` when no app runs
  --version         print the version
  --help            print this help";

/// Parses the arguments after the program name.
pub fn parse_args(args: impl IntoIterator<Item = OsString>) -> Result<Command, String> {
    let mut config_dir = None;
    let mut endpoint = None;
    let mut launch_app = true;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--config-dir") => {
                config_dir = Some(PathBuf::from(value(&mut args, "--config-dir")?))
            }
            Some("--endpoint") => endpoint = Some(IpcEndpoint::at(value(&mut args, "--endpoint")?)),
            Some("--no-launch") => launch_app = false,
            Some("--version" | "-V") => return Ok(Command::Version),
            Some("--help" | "-h") => return Ok(Command::Help),
            _ => return Err(format!("unknown argument {}", arg.to_string_lossy())),
        }
    }
    let config_dir = match config_dir {
        Some(dir) => dir,
        None => default_config_dir().map_err(|e| e.to_string())?,
    };
    let endpoint = match endpoint {
        Some(endpoint) => endpoint,
        None => IpcEndpoint::for_current_user().map_err(|e| e.to_string())?,
    };
    Ok(Command::Serve(BridgeConfig {
        config_dir,
        endpoint,
        launch_app,
    }))
}

fn value(args: &mut impl Iterator<Item = OsString>, flag: &str) -> Result<OsString, String> {
    args.next().ok_or_else(|| format!("{flag} needs a value"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Command, String> {
        parse_args(args.iter().map(OsString::from))
    }

    #[test]
    fn defaults_serve_this_users_app() {
        let Ok(Command::Serve(config)) = parse(&[]) else {
            panic!("no arguments serve");
        };
        assert!(config.launch_app);
        assert!(config.config_dir.ends_with("moorline"));
        assert_eq!(config.endpoint, IpcEndpoint::for_current_user().unwrap());
    }

    #[test]
    fn flags_override_the_defaults() {
        let Ok(Command::Serve(config)) = parse(&[
            "--config-dir",
            "/x/moorline",
            "--endpoint",
            "pipe",
            "--no-launch",
        ]) else {
            panic!("flags serve");
        };
        assert_eq!(config.config_dir, PathBuf::from("/x/moorline"));
        assert_eq!(config.endpoint, IpcEndpoint::at("pipe"));
        assert!(!config.launch_app);
    }

    #[test]
    fn version_help_and_mistakes() {
        assert!(matches!(parse(&["--version"]), Ok(Command::Version)));
        assert!(matches!(parse(&["-h"]), Ok(Command::Help)));
        assert!(
            parse(&["--endpoint"])
                .unwrap_err()
                .contains("needs a value")
        );
        assert!(
            parse(&["--verbose"])
                .unwrap_err()
                .contains("unknown argument")
        );
    }
}
