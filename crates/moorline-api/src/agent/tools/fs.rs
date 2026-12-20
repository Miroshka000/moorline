use super::HostRef;
use crate::agent::ToolClass;
use crate::sftp::FileEntry;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct FsListReq {
    pub host: HostRef,
    pub path: String,
    #[serde(default)]
    pub show_hidden: bool,
    pub cursor: Option<String>,
    /// Default `DEFAULT_LIST_LIMIT`, at most `MAX_LIST_LIMIT`.
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct FsListResult {
    pub path: String,
    pub entries: Vec<FileEntry>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct FsReadReq {
    pub host: HostRef,
    pub path: String,
    /// First line to return, counted from 0.
    #[serde(default)]
    pub offset_line: u64,
    /// Default `DEFAULT_READ_LINES`; the result is also cut to `MAX_RESULT_BYTES`.
    pub max_lines: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct FsReadResult {
    pub path: String,
    pub total_size: u64,
    pub offset_line: u64,
    /// Pass as `offset_line` to read on; `None` at end of file.
    pub next_line: Option<u64>,
    /// UTF-8 text, or base64 of the same bytes when `is_base64`.
    pub content: String,
    pub is_base64: bool,
    /// SHA-256 of the whole file, only when this result holds all of it; pass it to
    /// `fs_write.expect_sha256`.
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct FsWriteReq {
    pub host: HostRef,
    pub path: String,
    /// At most `MAX_FS_WRITE_BYTES` after decoding.
    pub content: String,
    #[serde(default)]
    pub is_base64: bool,
    pub mode: Option<u32>,
    /// Optimistic lock: fail with `KError::Conflict` if the file changed since you read it.
    pub expect_sha256: Option<String>,
    #[serde(default)]
    pub create_dirs: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum FsOp {
    Mkdir {
        path: String,
        #[serde(default)]
        recursive: bool,
    },
    /// Recursive removal never follows symlinks.
    Remove {
        path: String,
        #[serde(default)]
        recursive: bool,
    },
    Rename {
        from: String,
        to: String,
    },
    Chmod {
        path: String,
        mode: u32,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct FsOpReq {
    pub host: HostRef,
    pub op: FsOp,
}

impl FsOp {
    /// Recursive removal is Dangerous; everything else is a targeted change.
    pub fn class(&self) -> ToolClass {
        match self {
            FsOp::Remove {
                recursive: true, ..
            } => ToolClass::Dangerous,
            FsOp::Mkdir { .. } | FsOp::Remove { .. } | FsOp::Rename { .. } | FsOp::Chmod { .. } => {
                ToolClass::Write
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_recursive_remove_is_dangerous() {
        let path = || "/srv/x".to_owned();
        let remove = |recursive| FsOp::Remove {
            path: path(),
            recursive,
        };
        assert_eq!(remove(true).class(), ToolClass::Dangerous);
        assert_eq!(remove(false).class(), ToolClass::Write);
        let mkdir = FsOp::Mkdir {
            path: path(),
            recursive: true,
        };
        assert_eq!(mkdir.class(), ToolClass::Write);
    }
}
