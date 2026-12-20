use super::{AgentMode, LocalAccessMode};
use crate::agent::PermissionRule;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Default for [`AgentSettings::approval_timeout_secs`]: below the ~60 s request timeout of MCP clients.
pub const DEFAULT_APPROVAL_TIMEOUT_SECS: u32 = 45;

/// The user's agent permissions. Stored encrypted in the vault, never in `settings.toml`, so
/// neither an agent nor a stray process can rewrite them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct AgentSettings {
    /// Mode given to hosts created from now on.
    pub default_mode: AgentMode,
    pub local_access: LocalAccessMode,
    /// Checked deny → ask → allow; within each action the first match wins.
    pub rules: Vec<PermissionRule>,
    /// Extra sensitive local path globs, on top of the built-in list in `moorline-agent`.
    pub sensitive_paths: Vec<String>,
    /// Ask for Dangerous calls even in `Bypass` mode.
    pub dangerous_asks_in_bypass: bool,
    /// How long a call waits for a human before failing with `KError::ApprovalTimeout`.
    pub approval_timeout_secs: u32,
    /// Also confirm forwarded-agent signatures on hosts where agents cannot run commands
    /// (where they can, signatures are always confirmed).
    pub confirm_all_agent_signatures: bool,
}

impl Default for AgentSettings {
    fn default() -> Self {
        Self {
            default_mode: AgentMode::default(),
            local_access: LocalAccessMode::default(),
            rules: Vec::new(),
            sensitive_paths: Vec::new(),
            dangerous_asks_in_bypass: true,
            approval_timeout_secs: DEFAULT_APPROVAL_TIMEOUT_SECS,
            confirm_all_agent_signatures: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_deserialize_from_partial_json() {
        let s: AgentSettings = serde_json::from_str(r#"{"default_mode":"ask"}"#).unwrap();
        assert_eq!(s.default_mode, AgentMode::Ask);
        assert!(s.dangerous_asks_in_bypass);
        assert_eq!(s.approval_timeout_secs, DEFAULT_APPROVAL_TIMEOUT_SECS);
    }
}
