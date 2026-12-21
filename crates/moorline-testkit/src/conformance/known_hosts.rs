//! `known_hosts`: keys of saved hosts are keyed by `(host, endpoint)`, quick connections by
//! endpoint alone, and the two never mix (two `10.0.0.5:22` behind different bastions are
//! different machines). One entry per key type: saving the same type replaces it. Lookups are
//! sorted by key type; `list` holds every key, with a host id or without, sorted by endpoint,
//! host (none first) and key type. The store may hold other keys (fixtures): the suite works on
//! an endpoint of its own.

use super::{VaultFixture, expect_locked, ok};
use crate::fixtures::fixture_time;
use moorline_api::KError;
use moorline_api::ids::HostId;
use moorline_api::model::KnownHost;
use moorline_api::store::KnownHosts;

const SUITE: &str = "known_hosts";

fn entry(host: Option<HostId>, endpoint: &str, key_type: &str, fingerprint: &str) -> KnownHost {
    KnownHost {
        host,
        endpoint: endpoint.to_owned(),
        key_type: key_type.to_owned(),
        fingerprint: fingerprint.to_owned(),
        public_key: format!("{key_type} AAAA{fingerprint}"),
        first_seen: fixture_time(),
    }
}

async fn lookup(store: &dyn KnownHosts, host: Option<HostId>, endpoint: &str) -> Vec<KnownHost> {
    ok(store.lookup(host, endpoint).await, "known_hosts: lookup")
}

/// The order of `list`: endpoint, host (none first), key type.
fn list_order(entry: &KnownHost) -> (&str, Option<HostId>, &str) {
    (&entry.endpoint, entry.host, &entry.key_type)
}

/// The keys `list` returns for `endpoint`, in its order.
async fn listed_at(store: &dyn KnownHosts, endpoint: &str) -> Vec<KnownHost> {
    let all = ok(store.list().await, "known_hosts: list");
    assert!(
        all.windows(2)
            .all(|pair| list_order(&pair[0]) <= list_order(&pair[1])),
        "{SUITE}: list is sorted by endpoint, host (none first) and key type"
    );
    all.into_iter()
        .filter(|entry| entry.endpoint == endpoint)
        .collect()
}

/// Runs the `known_hosts` suite.
pub async fn known_hosts(store: &dyn KnownHosts, fx: &VaultFixture<'_>) {
    let (a, b) = (Some(HostId::new()), Some(HostId::new()));
    let port = 20_000 + u16::from(uuid::Uuid::new_v4().as_bytes()[0]);
    let endpoint = format!("10.0.0.5:{port}");
    let quick = keys_do_not_mix(store, a, b, &endpoint).await;
    one_key_per_type(store, a, &endpoint).await;
    listing(store, a, b, &endpoint).await;
    removal(store, a, &endpoint, quick).await;
    locked(store, a, &endpoint, fx).await;
}

/// Returns the quick-connection entry it saved.
async fn keys_do_not_mix(
    store: &dyn KnownHosts,
    a: Option<HostId>,
    b: Option<HostId>,
    ep: &str,
) -> KnownHost {
    let first = entry(a, ep, "ssh-ed25519", "SHA256:first");
    ok(store.save(first.clone()).await, "known_hosts: save");
    assert_eq!(
        lookup(store, a, ep).await,
        vec![first.clone()],
        "{SUITE}: lookup by host"
    );
    let other = lookup(store, b, ep).await;
    assert!(
        other.is_empty(),
        "{SUITE}: another host behind another bastion"
    );
    assert!(
        lookup(store, None, ep).await.is_empty(),
        "{SUITE}: a quick connection"
    );

    let quick = entry(None, ep, "ssh-ed25519", "SHA256:quick");
    ok(
        store.save(quick.clone()).await,
        "known_hosts: save a quick-connection key",
    );
    assert_eq!(
        lookup(store, None, ep).await,
        vec![quick.clone()],
        "{SUITE}: lookup by endpoint"
    );
    assert_eq!(
        lookup(store, a, ep).await,
        vec![first],
        "{SUITE}: host keys stay apart"
    );
    quick
}

async fn one_key_per_type(store: &dyn KnownHosts, a: Option<HostId>, ep: &str) {
    let replaced = entry(a, ep, "ssh-ed25519", "SHA256:second");
    ok(
        store.save(replaced.clone()).await,
        "known_hosts: save a new key of the same type",
    );
    let rsa = entry(a, ep, "ssh-rsa", "SHA256:rsa");
    ok(
        store.save(rsa.clone()).await,
        "known_hosts: save a key of another type",
    );
    let found = lookup(store, a, ep).await;
    assert_eq!(
        found,
        vec![replaced, rsa],
        "{SUITE}: one key per type, sorted by key type"
    );
}

/// `list` shows the keys of every host and of quick connections alike, and forgets removed ones.
async fn listing(store: &dyn KnownHosts, a: Option<HostId>, b: Option<HostId>, ep: &str) {
    let other = entry(b, ep, "ssh-ed25519", "SHA256:other");
    ok(
        store.save(other).await,
        "known_hosts: save a key of another host",
    );
    let mut expected = Vec::new();
    for host in [None, a, b] {
        expected.extend(lookup(store, host, ep).await);
    }
    expected.sort_by(|x, y| list_order(x).cmp(&list_order(y)));
    assert_eq!(expected.len(), 4, "{SUITE}: keys saved so far");
    assert_eq!(
        listed_at(store, ep).await,
        expected,
        "{SUITE}: list holds the keys of hosts and of quick connections"
    );

    ok(
        store.remove(b, ep).await,
        "known_hosts: remove a host's keys",
    );
    let listed = listed_at(store, ep).await;
    assert!(
        listed.iter().all(|entry| entry.host != b),
        "{SUITE}: list forgets removed keys"
    );
    assert_eq!(listed.len(), 3, "{SUITE}: list keeps the other keys");
}

async fn removal(store: &dyn KnownHosts, a: Option<HostId>, ep: &str, quick: KnownHost) {
    ok(store.remove(a, ep).await, "known_hosts: remove");
    assert!(
        lookup(store, a, ep).await.is_empty(),
        "{SUITE}: remove drops every key"
    );
    expect_err!(
        store.remove(a, ep).await,
        KError::NotFound(_),
        "{SUITE}: remove twice"
    );
    assert_eq!(
        lookup(store, None, ep).await,
        vec![quick],
        "{SUITE}: other keys stay"
    );
    ok(store.remove(None, ep).await, "known_hosts: clean up");
    assert!(
        listed_at(store, ep).await.is_empty(),
        "{SUITE}: list after every key is removed"
    );
}

async fn locked(store: &dyn KnownHosts, a: Option<HostId>, ep: &str, fx: &VaultFixture<'_>) {
    fx.lock(SUITE).await;
    expect_locked(store.lookup(a, ep).await, "known_hosts: lookup");
    expect_locked(store.list().await, "known_hosts: list");
    expect_locked(
        store.save(entry(a, ep, "x", "y")).await,
        "known_hosts: save",
    );
    expect_locked(store.remove(a, ep).await, "known_hosts: remove");
    fx.unlock(SUITE).await;
}
