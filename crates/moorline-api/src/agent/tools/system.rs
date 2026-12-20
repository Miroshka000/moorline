use super::HostRef;
use crate::agent::ToolClass;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ServiceReq {
    pub host: HostRef,
    pub unit: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ServiceStatus {
    pub unit: String,
    pub active: String,
    pub sub: String,
    pub enabled: String,
    pub since: Option<String>,
    pub main_pid: Option<u32>,
    pub recent_log: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ServiceAction {
    Start,
    Stop,
    Restart,
    Reload,
    Enable,
    Disable,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ServiceActionReq {
    pub host: HostRef,
    pub unit: String,
    pub action: ServiceAction,
}

/// Files are read over SFTP, never through a shell.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum LogSource {
    Journal { unit: Option<String> },
    File { path: String },
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct LogsReq {
    pub host: HostRef,
    pub source: LogSource,
    /// `30m`, `2h`, `1d`, `2026-12-20`, `2026-12-20 14:05` or RFC 3339.
    pub since: Option<String>,
    /// Last lines to return.
    #[serde(default = "super::limits::default_log_lines")]
    pub lines: u32,
    /// Plain substring, applied by moorline after reading.
    pub grep: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct TextResult {
    pub text: String,
    pub truncated: bool,
}

impl ServiceAction {
    /// Stopping or disabling a unit is Dangerous; the rest is a targeted change.
    pub fn class(&self) -> ToolClass {
        match self {
            ServiceAction::Stop | ServiceAction::Disable => ToolClass::Dangerous,
            ServiceAction::Start
            | ServiceAction::Restart
            | ServiceAction::Reload
            | ServiceAction::Enable => ToolClass::Write,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_and_disable_are_dangerous() {
        for (action, class) in [
            (ServiceAction::Start, ToolClass::Write),
            (ServiceAction::Restart, ToolClass::Write),
            (ServiceAction::Reload, ToolClass::Write),
            (ServiceAction::Enable, ToolClass::Write),
            (ServiceAction::Stop, ToolClass::Dangerous),
            (ServiceAction::Disable, ToolClass::Dangerous),
        ] {
            assert_eq!(action.class(), class, "{action:?}");
        }
    }
}
