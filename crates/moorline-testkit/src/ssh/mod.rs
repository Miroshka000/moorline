//! The fake SSH layer: sessions, canned commands, interactive shells.

mod channels;
mod connect;
mod demo_commands;
mod exec_table;
mod manager_impl;
mod session_manager;
pub(crate) mod shell;
mod stream;

pub use connect::FAKE_SERVER_VERSION;
pub use exec_table::*;
pub use session_manager::{FAKE_IDLE_DISCONNECT, FakeSessionManager, FakeSshDeps};
