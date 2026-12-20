//! Scripted humans: [`AutoInteraction`] answers host-key, password and signature questions,
//! [`ScriptedApprover`] answers agent approvals and records what it was asked and withdrawn.

mod auto_interaction;
mod scripted_approver;

pub use auto_interaction::*;
pub use scripted_approver::*;
