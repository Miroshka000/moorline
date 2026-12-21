use super::builder::Local;
use super::tokens::expand_host_name;
use chrono::Utc;
use moorline_api::agent::AgentMode;
use moorline_api::ids::HostId;
use moorline_api::model::{Host, HostAppearance};
use ssh2_config::{ForwardAgent, HostParams};
use std::collections::BTreeMap;

/// Port when the config names none.
const DEFAULT_PORT: u16 = 22;

/// The preview host `name` resolves to with `params`, labelled `label`; its jump hosts and
/// proxy are the caller's to fill in.
pub(super) fn host_record(
    id: HostId,
    label: &str,
    name: &str,
    params: &HostParams,
    local: &Local,
) -> Host {
    let address = params
        .host_name
        .as_deref()
        .map_or_else(|| name.to_owned(), |h| expand_host_name(h, name));
    let now = Utc::now();
    Host {
        id,
        label: label.to_owned(),
        address,
        port: params.port.unwrap_or(DEFAULT_PORT),
        username: params.user.clone().unwrap_or_else(|| local.user.clone()),
        group: None,
        tags: Vec::new(),
        identity: None,
        jump_hosts: Vec::new(),
        proxy: None,
        agent_forwarding: matches!(
            params.forward_agent,
            Some(ForwardAgent::Yes | ForwardAgent::Socket(_))
        ),
        keepalive_secs: keepalive_secs(params),
        env: env(params),
        startup_command: None,
        pinned_snippets: Vec::new(),
        agent_mode: AgentMode::default(),
        appearance: HostAppearance::default(),
        notes: String::new(),
        created_at: now,
        updated_at: now,
    }
}

fn keepalive_secs(params: &HostParams) -> Option<u32> {
    params
        .server_alive_interval
        .map(|interval| interval.as_secs())
        .filter(|secs| *secs > 0)
        .and_then(|secs| u32::try_from(secs).ok())
}

fn env(params: &HostParams) -> BTreeMap<String, String> {
    params
        .set_env
        .as_ref()
        .map(|set_env| set_env.0.iter().cloned().collect())
        .unwrap_or_default()
}
