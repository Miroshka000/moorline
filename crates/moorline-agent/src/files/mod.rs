//! `fs_list`, `fs_read`, `fs_write` and `fs_op`: remote files over SFTP, never through a shell.
//! The policy sees the real path after `realpath` (and the written one when it differs), and the
//! call then acts on that real path.

mod list;
mod op;
mod page_text;
mod paths;
mod read;
mod read_page;
mod write;

pub use paths::*;
