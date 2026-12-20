//! moorline-testkit: in-memory fakes of every moorline-api trait, `fake_core()`, the
//! conformance suites and the docker sshd harness.
//!
//! **Owner: P0 foundation** (see PLAN.md). Only that package edits this crate in round 1.
//! - `fake_core() -> moorline_api::core::Core`: the whole core on fakes, for UI and agent work.
//! - `conformance::*`: async test suites per trait (`host_store`, `remote_fs`, `audit_log`, …),
//!   run against the fakes here and against the real implementations in their own crates.
//!
//! Contracts: `moorline-api`. Read ARCHITECTURE.md before writing code.
