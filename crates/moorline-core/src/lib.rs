//! moorline-core: builds the [`moorline_api::core::Core`] from the real backends.
//! **Owner: I1 core-wiring** (round 2). Only `moorline-app` depends on this crate.
//!
//! I1 adds `pub async fn open(config: CoreConfig) -> KResult<Core>`: it creates the event bus
//! (`EVENT_BUS_CAPACITY`), opens the vault and hands each backend its `XDeps` (see PLAN.md).
//! This is the only crate that names concrete backend types. In round 1 the app runs on
//! `moorline_testkit::fake_core()` instead.
