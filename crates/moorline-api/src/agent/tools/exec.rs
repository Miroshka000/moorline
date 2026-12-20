use super::HostRef;
use crate::ids::JobId;
use crate::ssh::ExecOutput;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ExecReq {
    pub host: HostRef,
    pub command: String,
    pub cwd: Option<String>,
    /// Default 60. On timeout the remote processes are killed.
    pub timeout_secs: Option<u64>,
    /// Default 20s. Longer runs return a job instead of blocking. Set 0 to always return a job.
    pub background_after_secs: Option<u64>,
    /// Run with `sudo -n` (never prompts for a password); the call counts as Dangerous.
    #[serde(default)]
    pub sudo: bool,
    pub stdin: Option<String>,
}

/// Output is cut to `DEFAULT_RESULT_BYTES`, keeping its head and tail (`truncated` is set).
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ExecResult {
    Done(ExecOutput),
    Background { job: JobId },
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct JobReq {
    pub job: JobId,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct JobStatusReq {
    pub job: JobId,
    /// `stdout_next` from the previous call; 0 = from the start.
    #[serde(default)]
    pub stdout_from: u64,
    /// `stderr_next` from the previous call; 0 = from the start.
    #[serde(default)]
    pub stderr_from: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct JobStatus {
    pub job: JobId,
    pub running: bool,
    /// Output from `stdout_from` on, at most `DEFAULT_RESULT_BYTES` per stream.
    pub stdout: String,
    pub stdout_next: u64,
    pub stderr: String,
    pub stderr_next: u64,
    /// Part of the requested output was already dropped (a job keeps the last 1 MiB per stream).
    pub missed: bool,
    pub result: Option<ExecOutput>,
}
