//! Store behaviour beyond the conformance suites: deletes that reach other records, damaged
//! records, defaults.

mod support;

use chrono::Utc;
use moorline_api::KError;
use moorline_api::agent::{AgentSettings, PermissionRule, RuleAction, RuleScope};
use moorline_api::forward::{ForwardKind, ForwardSpec};
use moorline_api::ids::{ForwardId, GroupId, HostId};
use moorline_api::model::{Group, KnownHost};
use moorline_testkit::fixtures::new_host;
use support::TestVault;

fn forward(host: HostId) -> ForwardSpec {
    ForwardSpec {
        host,
        kind: ForwardKind::Dynamic {
            bind_addr: "127.0.0.1".into(),
            bind_port: 1080,
        },
        auto_start: false,
        label: None,
        created_by: None,
        expires_at: None,
    }
}

fn known(host: Option<HostId>) -> KnownHost {
    KnownHost {
        host,
        endpoint: "192.0.2.7:22".into(),
        key_type: "ssh-ed25519".into(),
        fingerprint: "SHA256:x".into(),
        public_key: "ssh-ed25519 AAAA".into(),
        first_seen: Utc::now(),
    }
}

fn group(name: &str, parent: Option<GroupId>) -> Group {
    Group {
        id: GroupId::new(),
        name: name.into(),
        parent,
        sort_index: 0,
    }
}

#[tokio::test]
async fn deleting_a_host_takes_its_forwards_and_trusted_keys() {
    let tv = TestVault::unlocked().await;
    let (doomed, kept) = (
        new_host("doomed", "192.0.2.7"),
        new_host("kept", "192.0.2.8"),
    );
    for host in [&doomed, &kept] {
        tv.parts.hosts.upsert_host(host.clone()).await.unwrap();
        let id = ForwardId::new();
        tv.parts
            .hosts
            .upsert_forward(id, forward(host.id))
            .await
            .unwrap();
        tv.parts
            .known_hosts
            .save(known(Some(host.id)))
            .await
            .unwrap();
    }
    tv.parts.known_hosts.save(known(None)).await.unwrap();
    tv.parts.hosts.delete_host(doomed.id).await.unwrap();

    let forwards = tv.parts.hosts.forwards().await.unwrap();
    assert_eq!(forwards.len(), 1);
    assert_eq!(forwards[0].1.host, kept.id);
    let keys = &tv.parts.known_hosts;
    assert!(
        keys.lookup(Some(doomed.id), "192.0.2.7:22")
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        keys.lookup(Some(kept.id), "192.0.2.7:22")
            .await
            .unwrap()
            .len(),
        1
    );
    assert_eq!(keys.lookup(None, "192.0.2.7:22").await.unwrap().len(), 1);
}

#[tokio::test]
async fn deleting_a_group_ungroups_its_hosts_and_lifts_its_subgroups() {
    let tv = TestVault::unlocked().await;
    let hosts = &tv.parts.hosts;
    let top = group("top", None);
    let middle = group("middle", Some(top.id));
    let bottom = group("bottom", Some(middle.id));
    for g in [&top, &middle, &bottom] {
        hosts.upsert_group(g.clone()).await.unwrap();
    }
    let mut member = new_host("member", "192.0.2.7");
    member.group = Some(middle.id);
    hosts.upsert_host(member.clone()).await.unwrap();

    hosts.delete_group(middle.id).await.unwrap();
    assert_eq!(hosts.host(member.id).await.unwrap().group, None);
    let groups = hosts.groups().await.unwrap();
    let lifted = groups.iter().find(|g| g.id == bottom.id).unwrap();
    assert_eq!(lifted.parent, Some(top.id));
    assert!(!groups.iter().any(|g| g.id == middle.id));
}

#[tokio::test]
async fn agent_settings_are_the_defaults_until_saved() {
    let tv = TestVault::unlocked().await;
    let settings = tv.parts.hosts.agent_settings().await.unwrap();
    assert_eq!(settings, AgentSettings::default());
}

#[tokio::test]
async fn damaged_agent_settings_are_an_error_never_the_defaults() {
    let tv = TestVault::unlocked().await;
    let rule = PermissionRule::parse("exec(rm *)", RuleAction::Deny, RuleScope::All).unwrap();
    let settings = AgentSettings {
        rules: vec![rule],
        ..AgentSettings::default()
    };
    tv.parts.hosts.set_agent_settings(settings).await.unwrap();
    let raw = tv.raw();
    let mut data: Vec<u8> = raw
        .query_row("SELECT data FROM agent_settings", [], |r| r.get(0))
        .unwrap();
    let last = data.len() - 1;
    data[last] ^= 0x80;
    raw.execute("UPDATE agent_settings SET data = ?1", [data])
        .unwrap();
    let read = tv.parts.hosts.agent_settings().await;
    assert!(matches!(read, Err(KError::Internal(_))), "{read:?}");
}

#[tokio::test]
async fn a_damaged_host_is_skipped_in_the_list_and_refused_by_id() {
    let tv = TestVault::unlocked().await;
    let (good, bad) = (new_host("good", "192.0.2.7"), new_host("bad", "192.0.2.8"));
    for host in [&good, &bad] {
        tv.parts.hosts.upsert_host(host.clone()).await.unwrap();
    }
    // Move the good record into the bad row: it no longer matches its AAD.
    tv.raw()
        .execute(
            "UPDATE hosts SET data = (SELECT data FROM hosts WHERE id = ?1) WHERE id = ?2",
            [good.id.to_string(), bad.id.to_string()],
        )
        .unwrap();
    assert_eq!(tv.parts.hosts.hosts().await.unwrap(), vec![good]);
    assert!(matches!(
        tv.parts.hosts.host(bad.id).await,
        Err(KError::Internal(_))
    ));
}
