//! Checks of the jump chains of preview hosts, for the warnings: `moorline-ssh` refuses a chain
//! that loops or is longer than [`MAX_JUMP_DEPTH`] once expanded, so the user should know now.

use moorline_api::ids::HostId;
use moorline_api::model::{Host, MAX_JUMP_DEPTH};
use std::collections::{HashMap, HashSet};

type Jumps<'a> = HashMap<HostId, &'a [HostId]>;

/// One warning per host whose chain loops back to it or is too long.
pub(super) fn chain_warnings(hosts: &[Host]) -> Vec<String> {
    let jumps: Jumps<'_> = hosts
        .iter()
        .map(|h| (h.id, h.jump_hosts.as_slice()))
        .collect();
    let mut lengths = HashMap::new();
    let mut warnings = Vec::new();
    for host in hosts {
        if reaches(&jumps, host.id, host.id) {
            warnings.push(format!(
                "host `{}`: ProxyJump leads back to this host",
                host.label
            ));
        } else if expanded_len(&jumps, host.id, &mut lengths) > MAX_JUMP_DEPTH {
            warnings.push(format!(
                "host `{}`: the ProxyJump chain is longer than {MAX_JUMP_DEPTH} hops",
                host.label
            ));
        }
    }
    warnings
}

fn reaches(jumps: &Jumps<'_>, from: HostId, target: HostId) -> bool {
    let mut stack: Vec<HostId> = jumps.get(&from).map(|j| j.to_vec()).unwrap_or_default();
    let mut seen = HashSet::new();
    while let Some(id) = stack.pop() {
        if id == target {
            return true;
        }
        if seen.insert(id) {
            stack.extend_from_slice(jumps.get(&id).copied().unwrap_or_default());
        }
    }
    false
}

/// Hops before `id` once every jump host's own chain is expanded in front of it. Saturates
/// instead of looping when the chain loops further up (those hosts have their own warning).
fn expanded_len(jumps: &Jumps<'_>, id: HostId, lengths: &mut HashMap<HostId, usize>) -> usize {
    if let Some(len) = lengths.get(&id) {
        return *len;
    }
    // Seen while being measured: a loop further up; stop counting there.
    lengths.insert(id, usize::MAX / 2);
    let direct = jumps.get(&id).copied().unwrap_or_default();
    let len = direct.iter().fold(0usize, |total, jump| {
        total.saturating_add(expanded_len(jumps, *jump, lengths).saturating_add(1))
    });
    lengths.insert(id, len);
    len
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use moorline_api::model::HostAppearance;
    use std::collections::BTreeMap;

    fn host(label: &str) -> Host {
        Host {
            id: HostId::new(),
            label: label.into(),
            address: label.into(),
            port: 22,
            username: "me".into(),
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
            agent_mode: Default::default(),
            appearance: HostAppearance::default(),
            notes: String::new(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
        }
    }

    #[test]
    fn counts_expanded_chains() {
        // d jumps through c and b; c through b; b through a: d expands to a, b, a, b, c.
        let mut hosts: Vec<Host> = ["a", "b", "c", "d"].map(host).into();
        hosts[1].jump_hosts = vec![hosts[0].id];
        hosts[2].jump_hosts = vec![hosts[1].id];
        hosts[3].jump_hosts = vec![hosts[2].id, hosts[1].id];
        let jumps: Jumps<'_> = hosts
            .iter()
            .map(|h| (h.id, h.jump_hosts.as_slice()))
            .collect();
        let mut lengths = HashMap::new();
        let len = |i: usize, lengths: &mut HashMap<HostId, usize>| {
            expanded_len(&jumps, hosts[i].id, lengths)
        };
        assert_eq!(len(0, &mut lengths), 0);
        assert_eq!(len(2, &mut lengths), 2);
        assert_eq!(len(3, &mut lengths), 5);
        assert!(chain_warnings(&hosts).is_empty());
    }

    #[test]
    fn reports_loops_and_long_chains() {
        let mut hosts: Vec<Host> = (0..11).map(|n| host(&format!("h{n}"))).collect();
        for n in 1..11 {
            hosts[n].jump_hosts = vec![hosts[n - 1].id];
        }
        let mut looped = host("self");
        looped.jump_hosts = vec![looped.id];
        hosts.push(looped);
        let warnings = chain_warnings(&hosts);
        assert_eq!(
            warnings,
            [
                "host `h9`: the ProxyJump chain is longer than 8 hops",
                "host `h10`: the ProxyJump chain is longer than 8 hops",
                "host `self`: ProxyJump leads back to this host",
            ]
        );
    }
}
