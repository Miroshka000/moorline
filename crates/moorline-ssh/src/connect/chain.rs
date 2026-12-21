//! Jump chains: a host's `jump_hosts`, outermost first, each preceded by its own expanded chain.

use moorline_api::ids::HostId;
use moorline_api::model::{Host, MAX_JUMP_DEPTH};
use moorline_api::{KError, KResult};
use std::collections::HashMap;

/// Every hop from the outermost jump host to `target`, which comes last. `hosts` holds the
/// hosts the chain may name. A loop, a chain with more than [`MAX_JUMP_DEPTH`] jump hosts, a
/// host with both jump hosts and a proxy, or a proxy on any hop but the first (only the first
/// hop opens a connection of its own) is `Invalid`; a missing jump host is `NotFound`.
pub(crate) fn expand(target: &Host, hosts: &HashMap<HostId, Host>) -> KResult<Vec<Host>> {
    let mut chain = Vec::new();
    visit(target, hosts, &mut Vec::new(), &mut chain)?;
    if let Some(later) = chain.iter().skip(1).find(|hop| hop.proxy.is_some()) {
        return Err(KError::Invalid(format!(
            "{} has a proxy but is reached through another host: only the first hop of a \
             jump chain can use a proxy",
            later.label
        )));
    }
    Ok(chain)
}

fn visit(
    host: &Host,
    hosts: &HashMap<HostId, Host>,
    path: &mut Vec<HostId>,
    chain: &mut Vec<Host>,
) -> KResult<()> {
    if path.contains(&host.id) {
        return Err(KError::Invalid(format!(
            "the jump chain loops through {}",
            host.label
        )));
    }
    if host.proxy.is_some() && !host.jump_hosts.is_empty() {
        return Err(KError::Invalid(format!(
            "{} has both jump hosts and a proxy: keep one",
            host.label
        )));
    }
    path.push(host.id);
    for jump in &host.jump_hosts {
        let jump_host = hosts
            .get(jump)
            .ok_or_else(|| KError::NotFound(format!("jump host {jump} of {}", host.label)))?;
        visit(jump_host, hosts, path, chain)?;
    }
    path.pop();
    if chain.len() >= MAX_JUMP_DEPTH && !path.is_empty() {
        return Err(KError::Invalid(format!(
            "the jump chain is longer than {MAX_JUMP_DEPTH} hosts"
        )));
    }
    chain.push(host.clone());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::model::{ProxyServer, ProxySpec};
    use moorline_testkit::fixtures::new_host;

    fn hosts(list: &[&Host]) -> HashMap<HostId, Host> {
        list.iter().map(|h| (h.id, (*h).clone())).collect()
    }

    fn labels(chain: &[Host]) -> Vec<&str> {
        chain.iter().map(|h| h.label.as_str()).collect()
    }

    #[test]
    fn a_host_without_jumps_is_its_own_chain() {
        let target = new_host("t", "10.0.0.1");
        let chain = expand(&target, &HashMap::new()).unwrap();
        assert_eq!(labels(&chain), ["t"]);
    }

    #[test]
    fn jump_hosts_expand_their_own_chains_first() {
        let b = new_host("b", "b");
        let mut a = new_host("a", "a");
        a.jump_hosts = vec![b.id];
        let c = new_host("c", "c");
        let mut t = new_host("t", "t");
        t.jump_hosts = vec![a.id, c.id];
        let chain = expand(&t, &hosts(&[&a, &b, &c])).unwrap();
        assert_eq!(labels(&chain), ["b", "a", "c", "t"]);
    }

    #[test]
    fn loops_are_invalid() {
        let mut a = new_host("a", "a");
        let mut b = new_host("b", "b");
        a.jump_hosts = vec![b.id];
        b.jump_hosts = vec![a.id];
        let mut t = new_host("t", "t");
        t.jump_hosts = vec![a.id];
        let all = hosts(&[&a, &b]);
        assert!(matches!(expand(&t, &all), Err(KError::Invalid(_))));
        let mut own = new_host("own", "own");
        own.jump_hosts = vec![own.id];
        let all = hosts(&[&own]);
        assert!(matches!(expand(&own, &all), Err(KError::Invalid(_))));
    }

    /// A chain of `jumps` hosts in front of a target, each jumping through the previous one.
    fn ladder(jumps: usize) -> (Host, HashMap<HostId, Host>) {
        let mut all = HashMap::new();
        let mut previous: Option<HostId> = None;
        for i in 0..jumps {
            let mut hop = new_host(&format!("j{i}"), "j");
            hop.jump_hosts = previous.into_iter().collect();
            previous = Some(hop.id);
            all.insert(hop.id, hop);
        }
        let mut target = new_host("t", "t");
        target.jump_hosts = previous.into_iter().collect();
        (target, all)
    }

    #[test]
    fn chains_longer_than_the_limit_are_invalid() {
        let (target, all) = ladder(MAX_JUMP_DEPTH);
        assert_eq!(expand(&target, &all).unwrap().len(), MAX_JUMP_DEPTH + 1);
        let (target, all) = ladder(MAX_JUMP_DEPTH + 1);
        assert!(matches!(expand(&target, &all), Err(KError::Invalid(_))));
    }

    #[test]
    fn missing_jump_hosts_are_not_found_and_proxy_with_jumps_is_invalid() {
        let mut t = new_host("t", "t");
        t.jump_hosts = vec![HostId::new()];
        assert!(matches!(
            expand(&t, &HashMap::new()),
            Err(KError::NotFound(_))
        ));
        let b = new_host("b", "b");
        t.jump_hosts = vec![b.id];
        t.proxy = Some(ProxySpec::Socks5(ProxyServer {
            address: "proxy".into(),
            port: 1080,
            username: None,
            identity: None,
        }));
        assert!(matches!(expand(&t, &hosts(&[&b])), Err(KError::Invalid(_))));
    }

    fn socks() -> Option<ProxySpec> {
        Some(ProxySpec::Socks5(ProxyServer {
            address: "proxy".into(),
            port: 1080,
            username: None,
            identity: None,
        }))
    }

    #[test]
    fn a_proxy_works_only_on_the_first_hop() {
        let mut first = new_host("first", "first");
        first.proxy = socks();
        let mut t = new_host("t", "t");
        t.jump_hosts = vec![first.id];
        assert_eq!(
            labels(&expand(&t, &hosts(&[&first])).unwrap()),
            ["first", "t"]
        );

        let plain = new_host("plain", "plain");
        let mut second = new_host("second", "second");
        second.proxy = socks();
        t.jump_hosts = vec![plain.id, second.id];
        let error = expand(&t, &hosts(&[&plain, &second])).unwrap_err();
        assert!(
            matches!(&error, KError::Invalid(m) if m.contains("second")),
            "{error}"
        );

        let mut both = new_host("both", "both");
        both.proxy = socks();
        both.jump_hosts = vec![plain.id];
        t.jump_hosts = vec![both.id];
        let error = expand(&t, &hosts(&[&plain, &both])).unwrap_err();
        assert!(
            matches!(&error, KError::Invalid(m) if m.contains("both")),
            "{error}"
        );
    }
}
