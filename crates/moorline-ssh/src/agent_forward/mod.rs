//! Agent forwarding, served by Moorline itself: shells of a host with `agent_forwarding` ask
//! for it, and every signature a program on that host requests goes through
//! `Interaction::confirm_agent_signature` when `AgentSettings::signature_needs_confirmation`
//! says so ("allow for N minutes" is remembered per host and key).

mod binding;
mod grants;
mod keyring;
mod protocol;
mod server;
mod sign;

pub(crate) use grants::AgentGrants;
pub(crate) use server::{AgentDeps, ForwardedAgent};
