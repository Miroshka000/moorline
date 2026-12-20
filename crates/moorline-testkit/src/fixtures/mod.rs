//! Demo data the fakes start with: hosts in groups, identities, snippets, saved forwards, agent
//! rules and known hosts, plus what the fake servers know about themselves (OS, containers,
//! units, files). Ids and timestamps are fixed ([`ids`], [`FIXTURE_TIME`]).

mod files;
mod hosts;
pub mod ids;
mod library;
mod remote;

pub use files::*;
pub use hosts::*;
pub use library::*;
pub use remote::*;

use chrono::{DateTime, Utc};
use moorline_api::agent::AgentSettings;
use moorline_api::forward::ForwardSpec;
use moorline_api::ids::ForwardId;
use moorline_api::model::{Group, Host, KnownHost, Snippet};

/// 2026-12-20 10:00:00 UTC: `created_at`, `first_seen` and friends of every fixture.
pub fn fixture_time() -> DateTime<Utc> {
    DateTime::from_timestamp(FIXTURE_TIME, 0).unwrap_or_default()
}

/// Seconds since the epoch of [`fixture_time`].
pub const FIXTURE_TIME: i64 = 1_797_760_800;

/// Everything a fake vault holds.
#[derive(Debug, Clone)]
pub struct Fixtures {
    pub hosts: Vec<Host>,
    pub groups: Vec<Group>,
    pub identities: Vec<FixtureIdentity>,
    pub snippets: Vec<Snippet>,
    pub forwards: Vec<(ForwardId, ForwardSpec)>,
    pub agent_settings: AgentSettings,
    pub known_hosts: Vec<KnownHost>,
}

impl Fixtures {
    /// Six hosts in three groups (one of them hidden from agents), three identities, snippets,
    /// two saved forwards, a few agent rules and known keys for every host but `staging`.
    pub fn demo() -> Self {
        Self {
            hosts: demo_hosts(),
            groups: demo_groups(),
            identities: demo_identities(),
            snippets: demo_snippets(),
            forwards: demo_forwards(),
            agent_settings: demo_agent_settings(),
            known_hosts: demo_known_hosts(),
        }
    }

    /// An empty vault with default agent settings.
    pub fn empty() -> Self {
        Self {
            hosts: Vec::new(),
            groups: Vec::new(),
            identities: Vec::new(),
            snippets: Vec::new(),
            forwards: Vec::new(),
            agent_settings: AgentSettings::default(),
            known_hosts: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::agent::AgentMode;

    #[test]
    fn demo_hosts_have_unique_ids_and_cover_every_agent_mode() {
        let fixtures = Fixtures::demo();
        let mut ids: Vec<_> = fixtures.hosts.iter().map(|h| h.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), fixtures.hosts.len());
        for mode in [
            AgentMode::Hidden,
            AgentMode::ReadOnly,
            AgentMode::Ask,
            AgentMode::AutoEdits,
            AgentMode::Bypass,
        ] {
            assert!(
                fixtures.hosts.iter().any(|h| h.agent_mode == mode),
                "{mode:?}"
            );
        }
    }

    #[test]
    fn references_point_at_existing_objects() {
        let fixtures = Fixtures::demo();
        let host_ids: Vec<_> = fixtures.hosts.iter().map(|h| h.id).collect();
        let group_ids: Vec<_> = fixtures.groups.iter().map(|g| g.id).collect();
        let identity_ids: Vec<_> = fixtures.identities.iter().map(|i| i.identity.id).collect();
        for host in &fixtures.hosts {
            assert!(
                host.group.is_none_or(|g| group_ids.contains(&g)),
                "{}",
                host.label
            );
            assert!(
                host.identity.is_none_or(|i| identity_ids.contains(&i)),
                "{}",
                host.label
            );
            assert!(
                host.jump_hosts.iter().all(|j| host_ids.contains(j)),
                "{}",
                host.label
            );
        }
        for (_, spec) in &fixtures.forwards {
            assert!(host_ids.contains(&spec.host));
        }
    }
}
