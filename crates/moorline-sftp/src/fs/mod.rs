//! The remote file system: [`SftpFsFactory`] hands out [`SftpFs`] per session.

mod factory;
mod sftp_fs;
mod tree;
mod write_file;

pub use factory::{SftpDeps, SftpFsFactory};
pub use sftp_fs::SftpFs;
pub(crate) use tree::make_dirs;
