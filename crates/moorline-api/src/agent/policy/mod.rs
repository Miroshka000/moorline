//! Who may do what. The user picks an [`AgentMode`] per host (modelled on Claude Code's
//! permission modes) and writes [`PermissionRule`](crate::agent::PermissionRule)s;
//! [`evaluate`] turns them into a [`Decision`] for one call.
//!
//! `moorline-agent` describes every call as a [`PolicyCall`]: one [`CallPart`] per host or
//! local file it touches, each remote part with a [`ToolClass`] and a [`RemoteSubject`].
//! Order of checks for a remote part:
//! 1. hidden host → deny (answered as `NotFound`);
//! 2. deny rules;
//! 3. read-only host and a non-Read class → deny;
//! 4. Dangerous (unless `Bypass` with `dangerous_asks_in_bypass` off) or an ask rule → ask;
//! 5. allow rules and grants, or the mode allows it → run;
//! 6. otherwise ask, offering an exact grant for this host.
//!
//! For a local part: deny rules → Moorline's secrets ([`MOORLINE_SECRET_PATHS`]) are denied →
//! special or sensitive paths ([`BUILTIN_SENSITIVE_PATHS`], `sensitive_paths`) and ask rules ask →
//! allow rules or `LocalAccessMode::Auto` run → otherwise ask, offering a local grant.
//!
//! A call with several parts (both ends of a transfer) gets the strictest of their decisions.

mod agent_settings;
mod call;
mod class;
mod decision;
mod evaluate;
mod grant;
mod local_paths;
mod mode;
#[cfg(test)]
mod tests;

pub use agent_settings::*;
pub use call::*;
pub use class::*;
pub use decision::*;
pub use evaluate::*;
pub use grant::*;
pub use local_paths::*;
pub use mode::*;
