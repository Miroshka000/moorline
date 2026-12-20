use crate::fixtures::{RemoteFacts, remote_facts};
use crate::sync::locked;
use moorline_api::ids::HostId;
use moorline_api::model::Host;
use std::collections::HashMap;
use std::sync::Mutex;

/// What each fake server knows about itself, starting from [`remote_facts`]; the docker and
/// service tools change it.
#[derive(Default)]
pub(super) struct RemoteState(Mutex<HashMap<HostId, RemoteFacts>>);

impl RemoteState {
    pub(super) fn facts(&self, host: &Host) -> RemoteFacts {
        self.with(host, |facts| facts.clone())
    }

    pub(super) fn with<T>(&self, host: &Host, f: impl FnOnce(&mut RemoteFacts) -> T) -> T {
        let mut all = locked(&self.0);
        f(all.entry(host.id).or_insert_with(|| remote_facts(host)))
    }
}
