//! moorline-testkit: in-memory fakes of every `moorline-api` trait, [`fake_core`], the
//! conformance suites and the testenv helper. Owned by P0 (see PLAN.md).
//!
//! - [`fake_core`] / [`FakeCore::builder`]: the whole `Core` on fakes, seeded with
//!   [`fixtures::Fixtures::demo`], for UI work, the agent bridge and tests. [`FakeCore`] also
//!   hands out the concrete fakes, so a test can script answers or inspect what happened.
//! - [`conformance`]: async suites over `&dyn Trait` that pin down behaviour every implementation
//!   shares (`NotFound`, `VaultLocked`, `Conflict`, paging, order, events). The fakes pass them
//!   here; P1–P6 run them against their real implementations.
//! - [`env::TestEnv`]: addresses, users and keys of the docker testenv (`testenv/`), plus netem
//!   and session-kill helpers for e2e tests.
//! - [`corpus`]: the shell-injection corpus for e2e tests of command building
//!   (`moorline_api::test_corpus`, the one source of it).
//! - [`ssh_keys`]: OpenSSH public key text and `SHA256:` fingerprints.
//!
//! The fakes run on tokio like the real backends: call them inside a tokio runtime (a GUI enters
//! one with `Runtime::enter`). Fixture ids and timestamps are fixed, so screenshots and snapshot
//! tests stay stable.

pub mod conformance;
mod core;
pub mod env;
pub mod fixtures;
pub mod ssh_keys;
mod sync;

mod agent;
mod forward;
mod interact;
mod settings;
mod sftp;
mod ssh;
mod store;
mod term;
mod vault;

pub use agent::*;
pub use core::*;
pub use forward::*;
pub use interact::*;
pub use moorline_api::test_corpus as corpus;
pub use settings::*;
pub use sftp::*;
pub use ssh::*;
pub use store::*;
pub use term::*;
pub use vault::*;
