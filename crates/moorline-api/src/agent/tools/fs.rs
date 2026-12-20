use super::{HostRef, MAX_LIST_LIMIT};
use crate::agent::ToolClass;
use crate::sftp::FileEntry;
use crate::shell::RemotePath;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct FsListReq {
    pub host: HostRef,
    pub path: RemotePath,
    #[serde(default)]
    pub show_hidden: bool,
    pub cursor: Option<String>,
    /// Entries per page.
    #[serde(default = "super::limits::default_list_limit")]
    #[schemars(range(min = 1, max = MAX_LIST_LIMIT))]
    pub limit: u32,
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
    pub path: RemotePath,
    /// First line to return, counted from 0. Ignored when `cursor` is given.
    #[serde(default)]
    pub offset_line: u64,
    /// Lines per call; the result is also cut to the size budget.
    #[serde(default = "super::limits::default_read_lines")]
    #[schemars(range(min = 1))]
    pub max_lines: u32,
    /// `next_cursor` from the previous call: continues without re-reading the file from the start.
    pub cursor: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct FsReadResult {
    pub path: String,
    pub total_size: u64,
    /// Line this result starts at.
    pub offset_line: u64,
    /// Pass as `cursor` to read on (it carries the byte offset); `None` at end of file.
    pub next_cursor: Option<String>,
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
    pub path: RemotePath,
    /// Text, or base64 when `is_base64`.
    pub content: String,
    #[serde(default)]
    pub is_base64: bool,
    /// Permission bits for a new file; setuid or setgid makes the write Dangerous.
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
        path: RemotePath,
        #[serde(default)]
        recursive: bool,
    },
    /// Recursive removal never follows symlinks.
    Remove {
        path: RemotePath,
        #[serde(default)]
        recursive: bool,
    },
    Rename {
        from: RemotePath,
        to: RemotePath,
    },
    Chmod {
        path: RemotePath,
        mode: u32,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct FsOpReq {
    pub host: HostRef,
    pub op: FsOp,
}

/// setuid and setgid: a program that runs with its owner's or group's rights.
const SET_ID_BITS: u32 = 0o6000;

impl FsWriteReq {
    /// A targeted change, Dangerous when it sets setuid or setgid.
    pub fn class(&self) -> ToolClass {
        if self.mode.is_some_and(|mode| mode & SET_ID_BITS != 0) {
            ToolClass::Dangerous
        } else {
            ToolClass::Write
        }
    }
}

impl FsOp {
    /// Recursive removal and setting setuid or setgid are Dangerous; the rest are targeted
    /// changes. `moorline-agent` raises the rename of a folder to Exec (it stats `from` first):
    /// a folder prepared elsewhere could otherwise be moved in place of a home or config folder.
    pub fn class(&self) -> ToolClass {
        match self {
            FsOp::Remove {
                recursive: true, ..
            } => ToolClass::Dangerous,
            FsOp::Chmod { mode, .. } if mode & SET_ID_BITS != 0 => ToolClass::Dangerous,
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
        let path = || RemotePath::new("/srv/x").unwrap();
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

    #[test]
    fn setuid_and_setgid_are_dangerous() {
        let chmod = |mode| FsOp::Chmod {
            path: RemotePath::new("/srv/x").unwrap(),
            mode,
        };
        assert_eq!(chmod(0o755).class(), ToolClass::Write);
        assert_eq!(chmod(0o4755).class(), ToolClass::Dangerous);
        assert_eq!(chmod(0o2755).class(), ToolClass::Dangerous);
        let write = |mode| FsWriteReq {
            host: "prod".into(),
            path: RemotePath::new("/srv/x").unwrap(),
            content: String::new(),
            is_base64: false,
            mode,
            expect_sha256: None,
            create_dirs: false,
        };
        assert_eq!(write(None).class(), ToolClass::Write);
        assert_eq!(write(Some(0o644)).class(), ToolClass::Write);
        assert_eq!(write(Some(0o4755)).class(), ToolClass::Dangerous);
    }
}
