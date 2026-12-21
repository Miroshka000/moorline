//! Conformance suites: async functions over `&dyn Trait` that pin down what every implementation
//! of a trait does, beyond what the types say. The fakes here pass them; P1–P6 run them against
//! their implementations (`#[tokio::test]`, e2e ones with `#[ignore = "needs testenv"]`). A suite
//! panics with `<suite>: <check>: …` on the first broken rule.
//!
//! Rules shared by the suites:
//! - an id that does not exist → `KError::NotFound`, also for deletes and removes;
//! - every vault-backed call while the vault is locked → `KError::VaultLocked`;
//! - lists come in a stable order: hosts and snippets by name without case, then id; groups by
//!   `sort_index`, name, id; identities by label, id; known keys of one place by key type, all
//!   known keys by endpoint, host (none first), key type; audit newest first;
//! - changes announce themselves on the bus (`HostsChanged` for hosts and groups,
//!   `AgentSettingsChanged`, `AuditAppended`, `SessionState`, `ForwardState`, `Transfer`).
//!
//! Each suite documents its own rules and what it expects from its fixture.

/// `$result` must be an `Err` matching `$pattern`.
macro_rules! expect_err {
    ($result:expr, $pattern:pat, $($context:tt)+) => {
        match $result {
            Err($pattern) => {}
            Err(other) => panic!(
                "{}: expected {}, got Err({other:?})",
                format!($($context)+),
                stringify!($pattern)
            ),
            Ok(_) => panic!("{}: expected {}, got Ok", format!($($context)+), stringify!($pattern)),
        }
    };
}

mod approver;
mod audit_log;
mod forward_manager;
mod host_store;
mod host_store_lists;
mod identity_store;
mod interaction;
mod known_hosts;
mod probe;
mod remote_fs;
mod remote_fs_changes;
mod session_exec;
pub mod session_manager;
mod transfer_checks;
mod transfer_control;
mod transfer_engine;
mod transfer_wait;
mod vault;

#[cfg(test)]
mod event_rate_tests;

pub use approver::{ApprovalHuman, approver};
pub use audit_log::{AuditTamper, audit_log};
pub use forward_manager::{ForwardFixture, forward_manager};
pub use host_store::host_store;
pub use identity_store::identity_store;
pub use interaction::{InteractionAnswer, InteractionHuman, interaction};
pub use known_hosts::known_hosts;
pub use probe::EventProbe;
pub use remote_fs::remote_fs;
pub use session_manager::{SessionFixture, session_manager};
pub use transfer_engine::{RemoteSide, TransferFixture, transfer_engine};
pub use vault::{VaultFixture, vault};

use moorline_api::KResult;
use std::time::Duration;

/// How long a suite waits for an event, a state or a transfer.
pub const WAIT: Duration = Duration::from_secs(30);

/// The value of `result`, or a panic naming the check.
#[track_caller]
pub(crate) fn ok<T>(result: KResult<T>, context: &str) -> T {
    match result {
        Ok(value) => value,
        Err(error) => panic!("{context}: unexpected error: {error:?}"),
    }
}

/// A fresh, unique name for objects a suite creates.
pub(crate) fn unique(prefix: &str) -> String {
    format!("{prefix}-{}", uuid::Uuid::new_v4().simple())
}

/// `result` must be `KError::VaultLocked`.
#[track_caller]
pub(crate) fn expect_locked<T>(result: KResult<T>, context: &str) {
    expect_err!(
        result,
        moorline_api::KError::VaultLocked,
        "{context} while locked"
    );
}
