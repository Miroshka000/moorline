//! Who may do what. The user picks an [`AgentMode`] per host (modelled on Claude Code's
//! permission modes) and writes [`PermissionRule`](crate::agent::PermissionRule)s;
//! [`evaluate`] turns them into a [`Decision`] for one call.
//!
//! `moorline-agent` describes every call as a [`PolicyCall`]: one [`CallPart`] per host or
//! local file it touches, each remote part with a [`ToolClass`]. Order of checks for a part:
//! 1. hidden host → deny (answered as `NotFound`);
//! 2. deny rules;
//! 3. read-only host and a non-Read class → deny;
//! 4. local parts: Moorline's own secrets → deny, sensitive paths → ask;
//! 5. ask rules;
//! 6. Dangerous → ask (in `Bypass` only if `dangerous_asks_in_bypass`);
//! 7. allow rules and grants;
//! 8. local parts: [`LocalAccessMode`];
//! 9. the mode's default.
//!
//! A call with several parts (both ends of a transfer) gets the strictest of their decisions.

mod agent_settings;
mod call;
mod class;
mod decision;
mod evaluate;
mod mode;
#[cfg(test)]
mod tests;

pub use agent_settings::*;
pub use call::*;
pub use class::*;
pub use decision::*;
pub use evaluate::*;
pub use mode::*;
