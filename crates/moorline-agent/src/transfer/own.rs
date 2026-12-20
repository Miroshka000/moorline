use crate::sync::lock;
use moorline_api::ids::{HostId, TransferId};
use std::collections::VecDeque;
use std::sync::Mutex;

/// Transfers remembered at most; the oldest are forgotten first.
const MAX_REMEMBERED: usize = 1024;

/// Transfers agents started: by whom and on which hosts. `transfer_status` shows no other
/// transfer, and none on a host hidden since.
#[derive(Default)]
pub struct OwnTransfers(Mutex<VecDeque<OwnTransfer>>);

struct OwnTransfer {
    id: TransferId,
    client: String,
    hosts: Vec<HostId>,
}

impl OwnTransfers {
    pub fn add(&self, id: TransferId, client: &str, hosts: Vec<HostId>) {
        let mut list = lock(&self.0);
        if list.len() == MAX_REMEMBERED {
            list.pop_front();
        }
        list.push_back(OwnTransfer {
            id,
            client: client.to_owned(),
            hosts,
        });
    }

    /// `client` started `id` and none of its hosts is hidden now.
    pub fn visible_to(&self, id: TransferId, client: &str, hidden: &[HostId]) -> bool {
        lock(&self.0).iter().any(|t| {
            t.id == id && t.client == client && !t.hosts.iter().any(|h| hidden.contains(h))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_starting_client_sees_a_transfer_and_old_ones_are_forgotten() {
        let own = OwnTransfers::default();
        let host = HostId::new();
        let first = TransferId::new();
        own.add(first, "a", vec![host]);
        assert!(own.visible_to(first, "a", &[]));
        assert!(!own.visible_to(first, "b", &[]));
        assert!(!own.visible_to(first, "a", &[host]));
        for _ in 0..MAX_REMEMBERED {
            own.add(TransferId::new(), "a", Vec::new());
        }
        assert!(!own.visible_to(first, "a", &[]));
    }
}
