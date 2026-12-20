use crate::sync::locked;
use moorline_api::ids::HostId;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// What a fake command prints and how long it runs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CannedOutput {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i32,
    /// Simulated run time: timeouts, background jobs and kills see it.
    pub duration: Duration,
}

impl CannedOutput {
    pub fn stdout(text: impl Into<String>) -> Self {
        Self {
            stdout: text.into(),
            ..Self::default()
        }
    }

    pub fn stderr(text: impl Into<String>, exit_code: i32) -> Self {
        Self {
            stderr: text.into(),
            exit_code,
            ..Self::default()
        }
    }
}

/// Where a fake command runs.
#[derive(Debug, Clone, Default)]
pub struct ExecContext {
    pub hostname: String,
    pub user: String,
    pub home: String,
    pub cwd: Option<String>,
    pub env: BTreeMap<String, String>,
    pub stdin: Option<String>,
}

/// Canned answers of the fake hosts: an exact command line → output, for one host or for all.
/// Lines not in the table fall back to built-ins: `echo …`, `sleep N`, `cat` (stdin), `exit N`,
/// `true`, `false`, `pwd`, `hostname`, `whoami`, `printenv NAME`; anything else is
/// `sh: 1: <cmd>: not found`, exit 127. Shared by every session of a fake core.
#[derive(Debug, Clone, Default)]
pub struct ExecTable(Arc<Mutex<Table>>);

/// `(host or every host, command line)` → output.
type Table = HashMap<(Option<HostId>, String), CannedOutput>;

impl ExecTable {
    /// `uptime`, `df -h`, `free -m`, `uname -a`, `ls` and the commands the `session_manager`
    /// conformance suite runs.
    pub fn demo() -> Self {
        let table = Self::default();
        for (command, output) in super::demo_commands::demo_commands() {
            table.set(None, command, output);
        }
        table
    }

    /// Answer `command` with `output` on `host` (`None` = every host).
    pub fn set(&self, host: Option<HostId>, command: &str, output: CannedOutput) {
        locked(&self.0).insert((host, command.to_owned()), output);
    }

    /// What `command` prints on `host`.
    pub fn run(&self, host: Option<HostId>, command: &str, cx: &ExecContext) -> CannedOutput {
        let table = locked(&self.0);
        let canned = table
            .get(&(host, command.to_owned()))
            .or_else(|| table.get(&(None, command.to_owned())));
        match canned {
            Some(output) => output.clone(),
            None => builtin(command.trim(), cx),
        }
    }
}

fn builtin(command: &str, cx: &ExecContext) -> CannedOutput {
    let (word, rest) = command.split_once(' ').unwrap_or((command, ""));
    match word {
        "" | "true" => CannedOutput::default(),
        "false" => CannedOutput::stderr("", 1),
        "echo" => CannedOutput::stdout(format!("{rest}\n")),
        "cat" if rest.is_empty() => CannedOutput::stdout(cx.stdin.clone().unwrap_or_default()),
        "exit" => CannedOutput::stderr("", rest.trim().parse().unwrap_or(0)),
        "pwd" => CannedOutput::stdout(format!("{}\n", cx.cwd.as_deref().unwrap_or(&cx.home))),
        "hostname" => CannedOutput::stdout(format!("{}\n", cx.hostname)),
        "whoami" => CannedOutput::stdout(format!("{}\n", cx.user)),
        "printenv" => match cx.env.get(rest.trim()) {
            Some(value) => CannedOutput::stdout(format!("{value}\n")),
            None => CannedOutput::stderr("", 1),
        },
        "sleep" => match rest.trim().parse::<f64>() {
            Ok(secs) if secs >= 0.0 => CannedOutput {
                duration: Duration::from_secs_f64(secs),
                ..CannedOutput::default()
            },
            _ => CannedOutput::stderr("sleep: invalid time interval\n", 1),
        },
        _ => CannedOutput::stderr(format!("sh: 1: {word}: not found\n"), 127),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_entries_win_then_builtins_answer() {
        let table = ExecTable::default();
        let host = HostId::new();
        table.set(None, "uptime", CannedOutput::stdout("up 1 day\n"));
        table.set(Some(host), "uptime", CannedOutput::stdout("up 2 days\n"));
        let cx = ExecContext {
            hostname: "web-1".into(),
            home: "/home/deploy".into(),
            ..ExecContext::default()
        };
        assert_eq!(table.run(Some(host), "uptime", &cx).stdout, "up 2 days\n");
        assert_eq!(table.run(None, "uptime", &cx).stdout, "up 1 day\n");
        assert_eq!(table.run(None, "hostname", &cx).stdout, "web-1\n");
        assert_eq!(table.run(None, "pwd", &cx).stdout, "/home/deploy\n");
        assert_eq!(table.run(None, "exit 3", &cx).exit_code, 3);
        assert_eq!(
            table.run(None, "sleep 2", &cx).duration,
            Duration::from_secs(2)
        );
        let missing = table.run(None, "rm -rf /", &cx);
        assert_eq!(
            (missing.exit_code, missing.stderr.as_str()),
            (127, "sh: 1: rm: not found\n")
        );
    }
}
