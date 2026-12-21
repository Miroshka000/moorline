//! The transfer engine: a queue of copies between this machine and servers.
//!
//! A transfer is planned (the source tree walked), its folders and links are made, then its
//! files go through [`slots`] (at most `Settings::parallel_files()` files at once over all
//! transfers). Each server side has a [`pool`] of dedicated connections per host; a file bigger
//! than `SEGMENTED_FILE_BYTES` is read and written over several of them at once. Inside a file,
//! [`copy`] keeps `TRANSFER_REQUESTS_IN_FLIGHT` chunks in flight and [`budget`] caps the bytes
//! held in memory by all transfers together.

mod budget;
mod conflict;
mod control;
mod copy;
mod engine;
mod file_task;
mod job;
mod local;
mod meta;
mod plan;
mod pool;
mod runner;
mod side;
mod slots;
mod validate;

pub use budget::TRANSFER_MEMORY_BUDGET;
pub use engine::{SftpTransferEngine, TransferDeps};
