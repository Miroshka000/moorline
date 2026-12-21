//! `host_store`: round trips, replace-by-id, `NotFound` on deletes of missing ids, list order,
//! events, `VaultLocked`. Works on a store that already holds data: it only checks its own
//! objects and removes them at the end.

use super::{EventProbe, VaultFixture, expect_locked, ok, unique};
use crate::fixtures::new_host;
use moorline_api::KError;
use moorline_api::event::CoreEvent;
use moorline_api::ids::HostId;
use moorline_api::model::Host;
use moorline_api::store::HostStore;
use tokio::sync::broadcast;

pub(super) const SUITE: &str = "host_store";

/// Runs the `host_store` suite.
pub async fn host_store(
    store: &dyn HostStore,
    fx: &VaultFixture<'_>,
    events: &broadcast::Sender<CoreEvent>,
) {
    let mut probe = EventProbe::new(events);
    let tag = unique("conformance");
    let mut hosts = create_in_order(store, &mut probe, &tag).await;
    replace(store, &hosts[0], &tag).await;
    delete(store, &mut probe, hosts.remove(2)).await;
    super::host_store_lists::groups(store, &mut probe, hosts[0].id).await;
    super::host_store_lists::snippets(store).await;
    super::host_store_lists::forwards(store, hosts[0].id).await;
    super::host_store_lists::agent_settings(store, &mut probe).await;
    locked(store, fx).await;
    for host in hosts {
        ok(store.delete_host(host.id).await, "host_store: clean up");
    }
}

pub(super) async fn changed(probe: &mut EventProbe, what: &str) {
    let what = format!("{SUITE}: HostsChanged after {what}");
    probe
        .expect(&what, |e| matches!(e, CoreEvent::HostsChanged))
        .await;
}

/// Three hosts whose labels sort as A, b, c without case; returned in creation order (b, A, c).
async fn create_in_order(store: &dyn HostStore, probe: &mut EventProbe, tag: &str) -> Vec<Host> {
    let labels = [
        format!("{tag}-b"),
        format!("{}-A", tag.to_uppercase()),
        format!("{tag}-c"),
    ];
    let mut created = Vec::new();
    for label in labels {
        let mut host = new_host(&label, "192.0.2.10");
        host.tags = vec![tag.to_owned()];
        ok(
            store.upsert_host(host.clone()).await,
            "host_store: upsert_host",
        );
        changed(probe, "upsert_host").await;
        let saved = ok(store.host(host.id).await, "host_store: host");
        assert_eq!(saved, host, "{SUITE}: host() returns what was saved");
        created.push(host);
    }
    let all = ok(store.hosts().await, "host_store: hosts");
    let key = |h: &Host| (h.label.to_lowercase(), h.id);
    let sorted = all.windows(2).all(|w| key(&w[0]) <= key(&w[1]));
    assert!(
        sorted,
        "{SUITE}: hosts() is sorted by label without case, then id"
    );
    let mine: Vec<&str> = all
        .iter()
        .filter(|h| h.tags.iter().any(|t| t == tag))
        .map(|h| h.label.as_str())
        .collect();
    let expected = [&created[1].label, &created[0].label, &created[2].label];
    assert_eq!(
        mine,
        expected.map(String::as_str),
        "{SUITE}: order of the new hosts"
    );
    created
}

async fn replace(store: &dyn HostStore, host: &Host, tag: &str) {
    let mut renamed = host.clone();
    renamed.label = format!("{tag}-renamed");
    ok(
        store.upsert_host(renamed.clone()).await,
        "host_store: upsert an existing host",
    );
    let all = ok(store.hosts().await, "host_store: hosts");
    let copies = all.iter().filter(|h| h.id == renamed.id).count();
    assert_eq!(copies, 1, "{SUITE}: upsert replaces by id");
    let saved = ok(store.host(renamed.id).await, "host_store: host");
    assert_eq!(
        saved.label, renamed.label,
        "{SUITE}: upsert keeps the new values"
    );
}

async fn delete(store: &dyn HostStore, probe: &mut EventProbe, doomed: Host) {
    ok(
        store.delete_host(doomed.id).await,
        "host_store: delete_host",
    );
    changed(probe, "delete_host").await;
    let gone = store.host(doomed.id).await;
    expect_err!(
        gone,
        KError::NotFound(_),
        "{SUITE}: host() of a deleted host"
    );
    let again = store.delete_host(doomed.id).await;
    expect_err!(again, KError::NotFound(_), "{SUITE}: delete_host twice");
    let unknown = store.host(HostId::new()).await;
    expect_err!(
        unknown,
        KError::NotFound(_),
        "{SUITE}: host() of an unknown id"
    );
}

async fn locked(store: &dyn HostStore, fx: &VaultFixture<'_>) {
    fx.lock(SUITE).await;
    let host = new_host("locked", "192.0.2.1");
    expect_locked(store.hosts().await, "host_store: hosts()");
    expect_locked(store.host(host.id).await, "host_store: host()");
    expect_locked(store.upsert_host(host).await, "host_store: upsert_host");
    expect_locked(store.groups().await, "host_store: groups()");
    expect_locked(store.snippets().await, "host_store: snippets()");
    expect_locked(store.forwards().await, "host_store: forwards()");
    expect_locked(store.agent_settings().await, "host_store: agent_settings()");
    let set = store.set_agent_settings(Default::default()).await;
    expect_locked(set, "host_store: set_agent_settings");
    let update = store.update_agent_settings(Box::new(|_| {})).await;
    expect_locked(update, "host_store: update_agent_settings");
    fx.unlock(SUITE).await;
    assert!(
        store.hosts().await.is_ok(),
        "{SUITE}: hosts() after unlocking"
    );
}
