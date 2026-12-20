use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// How much a remote action can change. Assigned per call by `moorline-agent` (ARCHITECTURE §5).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ToolClass {
    /// No side effects. Includes `exec` of a command from the built-in read-only allowlist.
    Read,
    /// A targeted change through a structured tool: write a file, restart a service, pull an image.
    Write,
    /// A free-form command: `exec` that is neither read-only nor dangerous.
    Exec,
    /// Destructive or wide-impact: recursive remove, stop/disable, docker rm/prune,
    /// `compose down`, `-R` forwards, non-loopback binds, `sudo`, commands matching danger patterns.
    Dangerous,
}
