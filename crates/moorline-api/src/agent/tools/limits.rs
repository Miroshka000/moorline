//! Defaults and caps of agent tool requests and results. Request defaults reach the MCP schema
//! as numbers (`default`, `maximum`), so the model sees them without reading code names.

/// Default size of one tool result (≈4k tokens).
pub const DEFAULT_RESULT_BYTES: usize = 16 * 1024;
/// Hard cap of one tool result (≈12k tokens; Claude Code's default MCP output limit is 25k tokens).
pub const MAX_RESULT_BYTES: usize = 48 * 1024;
/// Longest `exec` command line.
pub const MAX_COMMAND_BYTES: usize = 64 * 1024;
pub const DEFAULT_EXEC_TIMEOUT_SECS: u64 = 60;
pub const DEFAULT_BACKGROUND_AFTER_SECS: u64 = 20;
/// Items in a list result when no `limit` is given; lists are also cut to `MAX_RESULT_BYTES`.
pub const DEFAULT_LIST_LIMIT: u32 = 100;
pub const MAX_LIST_LIMIT: u32 = 500;
/// Lines `fs_read` returns when `max_lines` is not given.
pub const DEFAULT_READ_LINES: u32 = 400;
/// Lines `docker_logs` and `logs` return when not given.
pub const DEFAULT_LOG_LINES: u32 = 200;
pub const DEFAULT_AUDIT_TAIL_LIMIT: u32 = 50;
/// Largest file `fs_write` writes and `fs_read` hashes.
pub const MAX_FS_WRITE_BYTES: u64 = 1024 * 1024;
/// Output a background job keeps per stream; older output is dropped.
pub const JOB_OUTPUT_KEPT_BYTES: usize = 1024 * 1024;
/// Lifetime of an agent forward when `ttl_minutes` is not given, and its maximum.
pub const DEFAULT_FORWARD_TTL_MINUTES: u32 = 60;
pub const MAX_FORWARD_TTL_MINUTES: u32 = 24 * 60;

pub(super) fn default_exec_timeout_secs() -> u64 {
    DEFAULT_EXEC_TIMEOUT_SECS
}

pub(super) fn default_background_after_secs() -> u64 {
    DEFAULT_BACKGROUND_AFTER_SECS
}

pub(super) fn default_list_limit() -> u32 {
    DEFAULT_LIST_LIMIT
}

pub(super) fn default_read_lines() -> u32 {
    DEFAULT_READ_LINES
}

pub(super) fn default_log_lines() -> u32 {
    DEFAULT_LOG_LINES
}

pub(super) fn default_audit_tail_limit() -> u32 {
    DEFAULT_AUDIT_TAIL_LIMIT
}

pub(super) fn default_forward_ttl_minutes() -> u32 {
    DEFAULT_FORWARD_TTL_MINUTES
}
