//! moorline-sftp: the remote file system and the transfer engine on russh-sftp (package P2,
//! see PLAN.md).
//!
//! - [`SftpFsFactory`] implements `RemoteFsFactory`: one `sftp` subsystem channel per session,
//!   reopened after a reconnect; [`SftpFs`] is its `RemoteFs` (atomic writes, optimistic
//!   `expect_sha256`, recursive mkdir and remove that never follow symlinks).
//! - [`SftpTransferEngine`] implements `TransferEngine`: a queue of transfers between this
//!   machine and any number of servers, parallel like FileZilla on three levels (files at once,
//!   dedicated connections per host with big files split across them, pipelined requests inside
//!   a file), with bounded memory, `<name>.moorline-part` files, resume, verify, pause and cancel.
//!
//! Both talk to servers only through `SessionManager::open_subsystem` / `connect`; nothing here
//! builds a shell command. Names a server lists that would point outside their folder (`../x`,
//! `a/b`) are never used.
//!
//! Wiring (`moorline_core::open`):
//!
//! ```ignore
//! let fs = Arc::new(SftpFsFactory::new(SftpDeps { sessions: sessions.clone(), events: bus.clone() }));
//! let transfers = SftpTransferEngine::new(TransferDeps { sessions, hosts, settings, events: bus });
//! ```

mod channel;
mod fs;
mod hash;
mod path;
mod sync;
mod transfer;

pub use fs::{SftpDeps, SftpFs, SftpFsFactory};
pub use path::PART_SUFFIX;
pub use transfer::{SftpTransferEngine, TRANSFER_MEMORY_BUDGET, TransferDeps};
