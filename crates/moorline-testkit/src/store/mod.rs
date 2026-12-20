//! Fake vault-backed stores. Each checks the shared [`crate::VaultGate`] first, like the real
//! vault, and keeps the order the conformance suites require.

mod audit_log;
mod host_store;
mod identity_store;
mod known_hosts;

pub use audit_log::*;
pub use host_store::*;
pub use identity_store::*;
pub use known_hosts::*;
