//! Fake file systems of the fake servers and the fake transfer engine.

mod remote_fs;
mod transfer;
pub(crate) mod tree;
mod tree_ops;
mod world;

pub use remote_fs::*;
pub use transfer::{FakeTransferEngine, TransferPace};
pub use world::*;
