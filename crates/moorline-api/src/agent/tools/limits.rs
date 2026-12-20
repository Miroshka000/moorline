//! Size and time budgets of agent tool results.

/// Default size of one tool result (≈4k tokens).
pub const DEFAULT_RESULT_BYTES: usize = 16 * 1024;
/// Hard cap of one tool result (≈12k tokens; Claude Code's default MCP output limit is 25k tokens).
pub const MAX_RESULT_BYTES: usize = 48 * 1024;
/// Items in a list result when no `limit` is given; lists are also cut to `MAX_RESULT_BYTES`.
pub const DEFAULT_LIST_LIMIT: u32 = 100;
pub const MAX_LIST_LIMIT: u32 = 500;
/// Lines `fs_read` returns when `max_lines` is not given.
pub const DEFAULT_READ_LINES: u32 = 400;
/// Largest file `fs_write` writes and `fs_read` hashes.
pub const MAX_FS_WRITE_BYTES: u64 = 1024 * 1024;
/// Output a background job keeps per stream; older output is dropped.
pub const JOB_OUTPUT_KEPT_BYTES: usize = 1024 * 1024;
/// Lifetime of an agent forward when `ttl_minutes` is not given, and its maximum.
pub const DEFAULT_FORWARD_TTL_MINUTES: u32 = 60;
pub const MAX_FORWARD_TTL_MINUTES: u32 = 24 * 60;
