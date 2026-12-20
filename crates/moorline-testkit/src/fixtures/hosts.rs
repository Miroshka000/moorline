use super::fixture_time;
use super::ids::*;
use moorline_api::agent::AgentMode;
use moorline_api::ids::{GroupId, HostId, IdentityId};
use moorline_api::model::{Group, Host, HostAppearance};
use std::collections::BTreeMap;

/// A host with a fresh id and plain defaults (port 22, user `tester`, `ReadOnly`), for tests
/// that need one more host than the fixtures have.
pub fn new_host(label: &str, address: &str) -> Host {
    Host {
        id: HostId::new(),
        label: label.to_owned(),
        address: address.to_owned(),
        port: 22,
        username: "tester".to_owned(),
        group: None,
        tags: Vec::new(),
        identity: None,
        jump_hosts: Vec::new(),
        proxy: None,
        agent_forwarding: false,
        keepalive_secs: None,
        env: BTreeMap::new(),
        startup_command: None,
        pinned_snippets: Vec::new(),
        agent_mode: AgentMode::default(),
        appearance: HostAppearance::default(),
        notes: String::new(),
        created_at: fixture_time(),
        updated_at: fixture_time(),
    }
}

/// What differs between the demo hosts; the rest is in [`extras`].
struct HostSpec {
    id: HostId,
    label: &'static str,
    address: &'static str,
    port: u16,
    user: &'static str,
    group: GroupId,
    tags: &'static [&'static str],
    identity: IdentityId,
    mode: AgentMode,
    color: &'static str,
}

#[rustfmt::skip]
const DEMO_HOSTS: &[HostSpec] = &[
    HostSpec { id: WEB_1, label: "web-1", address: "10.0.1.11", port: 22, user: "deploy",
        group: PRODUCTION, tags: &["prod", "web"], identity: DEPLOY_KEY,
        mode: AgentMode::AutoEdits, color: "#2563eb" },
    HostSpec { id: WEB_2, label: "web-2", address: "10.0.1.12", port: 22, user: "deploy",
        group: PRODUCTION, tags: &["prod", "web"], identity: DEPLOY_KEY,
        mode: AgentMode::Ask, color: "#2563eb" },
    HostSpec { id: DB_1, label: "db-1", address: "10.0.2.21", port: 22, user: "admin",
        group: PRODUCTION, tags: &["prod", "db"], identity: ADMIN_PASSWORD,
        mode: AgentMode::ReadOnly, color: "#16a34a" },
    HostSpec { id: BASTION, label: "bastion", address: "bastion.example.net", port: 22,
        user: "jump", group: INFRA, tags: &["infra"], identity: AGENT_KEY,
        mode: AgentMode::ReadOnly, color: "#64748b" },
    HostSpec { id: STAGING, label: "staging", address: "staging.example.net", port: 2222,
        user: "deploy", group: STAGING_GROUP, tags: &["staging", "web"], identity: DEPLOY_KEY,
        mode: AgentMode::Bypass, color: "#d97706" },
    HostSpec { id: BACKUP, label: "backup", address: "10.0.9.99", port: 22, user: "backup",
        group: INFRA, tags: &["infra"], identity: DEPLOY_KEY,
        mode: AgentMode::Hidden, color: "#64748b" },
];

pub(super) fn demo_hosts() -> Vec<Host> {
    DEMO_HOSTS
        .iter()
        .map(|spec| {
            let mut host = new_host(spec.label, spec.address);
            host.id = spec.id;
            host.port = spec.port;
            host.username = spec.user.to_owned();
            host.group = Some(spec.group);
            host.tags = spec.tags.iter().map(|t| (*t).to_owned()).collect();
            host.identity = Some(spec.identity);
            host.agent_mode = spec.mode;
            host.appearance.color = Some(spec.color.to_owned());
            extras(&mut host);
            host
        })
        .collect()
}

/// Jump chains, pinned snippets, env and the like, so every `Host` field shows up somewhere.
fn extras(host: &mut Host) {
    if host.id == WEB_2 {
        host.pinned_snippets = vec![RESTART_NGINX];
    } else if host.id == DB_1 {
        host.jump_hosts = vec![BASTION];
    } else if host.id == BASTION {
        host.agent_forwarding = true;
        host.keepalive_secs = Some(30);
    } else if host.id == STAGING {
        host.env.insert("APP_ENV".to_owned(), "staging".to_owned());
        host.startup_command = Some("tmux new -As main".to_owned());
        host.notes = "Reset nightly from the production snapshot.".to_owned();
    }
}

pub(super) fn demo_groups() -> Vec<Group> {
    let group = |id, name: &str, sort_index| Group {
        id,
        name: name.to_owned(),
        parent: None,
        sort_index,
    };
    vec![
        group(PRODUCTION, "Production", 0),
        group(INFRA, "Infrastructure", 1),
        group(STAGING_GROUP, "Staging", 2),
    ]
}
