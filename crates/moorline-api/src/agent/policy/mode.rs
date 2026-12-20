use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// What AI agents may do on one host. Set by the user per host; agents can never change it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AgentMode {
    /// Agents cannot see the host: every call answers `NotFound`.
    Hidden,
    /// Read tools only.
    #[default]
    ReadOnly,
    /// Read tools run; everything else asks a human.
    Ask,
    /// Read and Write tools run; free-form `exec` and Dangerous calls ask.
    AutoEdits,
    /// Everything runs without asking, except ask rules and, by default, Dangerous calls.
    Bypass,
}

impl AgentMode {
    /// Agents may run commands on the host, with or without a question.
    pub fn can_run_commands(self) -> bool {
        matches!(self, Self::Ask | Self::AutoEdits | Self::Bypass)
    }
}

/// How agents may touch files on this machine (the user's PC). One global setting.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LocalAccessMode {
    /// Every local read or write asks a human.
    #[default]
    Ask,
    /// Local reads and writes run without asking; sensitive paths still ask.
    Auto,
}
