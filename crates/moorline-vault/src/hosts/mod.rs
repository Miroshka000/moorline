//! `HostStore`: hosts, groups, snippets, saved forwards and the agent settings.

mod agent_settings;
mod cascade;
mod host_store;

pub(crate) use agent_settings::save_default_agent_settings;
