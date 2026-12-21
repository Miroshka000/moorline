//! Checking a jump chain the way `moorline-ssh` will expand it: each jump host's own chain
//! comes before it; a cycle or more than `MAX_JUMP_DEPTH` hops is refused.

use moorline_api::ids::HostId;
use moorline_api::model::{Host, MAX_JUMP_DEPTH};
use std::collections::HashMap;

/// Why a jump chain cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JumpProblem {
    /// The chain comes back to a host already on the way (or to the host itself).
    Cycle(HostId),
    /// More hops than `MAX_JUMP_DEPTH` after expansion.
    TooDeep,
    /// A jump host that does not exist (deleted).
    Missing(HostId),
}

/// The full hop list for `host` with jump chain `jumps`, given every saved host.
pub fn expand(host: HostId, jumps: &[HostId], hosts: &[Host]) -> Result<Vec<HostId>, JumpProblem> {
    let chains: HashMap<HostId, &[HostId]> = hosts
        .iter()
        .map(|h| (h.id, h.jump_hosts.as_slice()))
        .collect();
    let mut path = vec![host];
    let mut hops = Vec::new();
    expand_into(jumps, &chains, &mut path, &mut hops)?;
    Ok(hops)
}

fn expand_into(
    jumps: &[HostId],
    chains: &HashMap<HostId, &[HostId]>,
    path: &mut Vec<HostId>,
    hops: &mut Vec<HostId>,
) -> Result<(), JumpProblem> {
    for &jump in jumps {
        if path.contains(&jump) {
            return Err(JumpProblem::Cycle(jump));
        }
        let own = chains.get(&jump).ok_or(JumpProblem::Missing(jump))?;
        path.push(jump);
        expand_into(own, chains, path, hops)?;
        path.pop();
        hops.push(jump);
        if hops.len() > MAX_JUMP_DEPTH {
            return Err(JumpProblem::TooDeep);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_testkit::fixtures::new_host;

    fn chain(hosts: &mut [Host], from: usize, to: &[usize]) {
        let ids: Vec<HostId> = to.iter().map(|&i| hosts[i].id).collect();
        hosts[from].jump_hosts = ids;
    }

    fn hosts(n: usize) -> Vec<Host> {
        (0..n)
            .map(|i| new_host(&format!("h{i}"), "10.0.0.1"))
            .collect()
    }

    #[test]
    fn jump_hosts_bring_their_own_chain_first() {
        let mut all = hosts(4);
        chain(&mut all, 1, &[0]);
        let hops = expand(all[3].id, &[all[1].id, all[2].id], &all).unwrap();
        assert_eq!(hops, [all[0].id, all[1].id, all[2].id]);
    }

    #[test]
    fn cycles_are_found_through_other_hosts() {
        let mut all = hosts(3);
        chain(&mut all, 1, &[2]);
        chain(&mut all, 2, &[0]);
        assert_eq!(
            expand(all[0].id, &[all[1].id], &all),
            Err(JumpProblem::Cycle(all[0].id))
        );
        assert_eq!(
            expand(all[0].id, &[all[0].id], &all),
            Err(JumpProblem::Cycle(all[0].id))
        );
    }

    #[test]
    fn long_chains_and_deleted_hosts_are_refused() {
        let mut all = hosts(MAX_JUMP_DEPTH + 2);
        for i in 1..=MAX_JUMP_DEPTH {
            chain(&mut all, i, &[i - 1]);
        }
        let last = all[MAX_JUMP_DEPTH + 1].id;
        assert_eq!(
            expand(last, &[all[MAX_JUMP_DEPTH].id], &all),
            Err(JumpProblem::TooDeep)
        );
        assert_eq!(
            expand(last, &[all[MAX_JUMP_DEPTH - 1].id], &all)
                .unwrap()
                .len(),
            MAX_JUMP_DEPTH
        );
        let gone = HostId::new();
        assert_eq!(expand(last, &[gone], &all), Err(JumpProblem::Missing(gone)));
    }
}
