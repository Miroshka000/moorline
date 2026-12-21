//! The `host_store` checks of groups, snippets, saved forwards and agent settings.

use super::host_store::{SUITE, changed};
use super::{EventProbe, ok, unique};
use moorline_api::KError;
use moorline_api::agent::{AgentSettings, PermissionRule, RuleAction, RuleScope};
use moorline_api::event::CoreEvent;
use moorline_api::forward::{ForwardKind, ForwardSpec};
use moorline_api::ids::{ForwardId, GroupId, HostId, SnippetId};
use moorline_api::model::{Group, Snippet};
use moorline_api::store::{AgentSettingsChange, HostStore};

fn group(name: String, sort_index: i32) -> Group {
    Group {
        id: GroupId::new(),
        name,
        parent: None,
        sort_index,
    }
}

pub(super) async fn groups(store: &dyn HostStore, probe: &mut EventProbe, member: HostId) {
    let name = unique("conformance-group");
    let late = group(format!("{name}-late"), i32::MAX);
    let early = group(format!("{name}-early"), i32::MAX - 1);
    for group in [&late, &early] {
        ok(
            store.upsert_group(group.clone()).await,
            "host_store: upsert_group",
        );
        changed(probe, "upsert_group").await;
    }
    let all = ok(store.groups().await, "host_store: groups");
    let key = |g: &Group| (g.sort_index, g.name.to_lowercase(), g.id);
    let sorted = all.windows(2).all(|w| key(&w[0]) <= key(&w[1]));
    assert!(
        sorted,
        "{SUITE}: groups() is sorted by sort_index, name, id"
    );

    let mut host = ok(store.host(member).await, "host_store: host");
    host.group = Some(late.id);
    ok(
        store.upsert_host(host).await,
        "host_store: move a host into a group",
    );
    for group in [&late, &early] {
        ok(
            store.delete_group(group.id).await,
            "host_store: delete_group",
        );
    }
    let kept = store.host(member).await.is_ok();
    assert!(kept, "{SUITE}: deleting a group keeps its hosts");
    let again = store.delete_group(late.id).await;
    expect_err!(again, KError::NotFound(_), "{SUITE}: delete_group twice");
}

pub(super) async fn snippets(store: &dyn HostStore) {
    let snippet = Snippet {
        id: SnippetId::new(),
        name: unique("conformance-snippet"),
        body: "uptime".into(),
        description: String::new(),
        tags: Vec::new(),
    };
    ok(
        store.upsert_snippet(snippet.clone()).await,
        "host_store: upsert_snippet",
    );
    let all = ok(store.snippets().await, "host_store: snippets");
    assert!(
        all.contains(&snippet),
        "{SUITE}: snippets() has the new snippet"
    );
    let key = |s: &Snippet| (s.name.to_lowercase(), s.id);
    let sorted = all.windows(2).all(|w| key(&w[0]) <= key(&w[1]));
    assert!(
        sorted,
        "{SUITE}: snippets() is sorted by name without case, then id"
    );
    ok(
        store.delete_snippet(snippet.id).await,
        "host_store: delete_snippet",
    );
    let again = store.delete_snippet(snippet.id).await;
    expect_err!(again, KError::NotFound(_), "{SUITE}: delete_snippet twice");
}

pub(super) async fn forwards(store: &dyn HostStore, host: HostId) {
    let id = ForwardId::new();
    let spec = ForwardSpec {
        host,
        kind: ForwardKind::Dynamic {
            bind_addr: "127.0.0.1".into(),
            bind_port: 1080,
        },
        auto_start: true,
        label: Some(unique("conformance-forward")),
        created_by: None,
        expires_at: None,
    };
    ok(
        store.upsert_forward(id, spec.clone()).await,
        "host_store: upsert_forward",
    );
    let saved = ok(store.forwards().await, "host_store: forwards");
    let found = saved
        .iter()
        .find(|(saved_id, _)| *saved_id == id)
        .map(|(_, s)| s);
    let fields = found.map(|s| (&s.kind, &s.label, s.auto_start));
    assert_eq!(
        fields,
        Some((&spec.kind, &spec.label, true)),
        "{SUITE}: a saved forward"
    );
    ok(store.delete_forward(id).await, "host_store: delete_forward");
    let again = store.delete_forward(id).await;
    expect_err!(again, KError::NotFound(_), "{SUITE}: delete_forward twice");
}

pub(super) async fn agent_settings(store: &dyn HostStore, probe: &mut EventProbe) {
    let original = ok(store.agent_settings().await, "host_store: agent_settings");
    let changed = set_settings(store, probe, &original).await;
    update_settings(store, probe, changed).await;
    concurrent_updates(store).await;
    ok(
        store.set_agent_settings(original).await,
        "host_store: restore agent settings",
    );
}

/// `set_agent_settings` round-trips and is announced; returns what it set.
async fn set_settings(
    store: &dyn HostStore,
    probe: &mut EventProbe,
    original: &AgentSettings,
) -> AgentSettings {
    let mut changed_settings = AgentSettings {
        approval_timeout_secs: 30,
        ..original.clone()
    };
    let rule = PermissionRule::parse("exec(uptime)", RuleAction::Allow, RuleScope::All);
    changed_settings
        .rules
        .push(ok(rule, "host_store: parse a rule"));
    let set = store.set_agent_settings(changed_settings.clone()).await;
    ok(set, "host_store: set_agent_settings");
    probe
        .expect("host_store: AgentSettingsChanged", |e| {
            matches!(e, CoreEvent::AgentSettingsChanged)
        })
        .await;
    let read = ok(store.agent_settings().await, "host_store: agent_settings");
    assert_eq!(read, changed_settings, "{SUITE}: agent settings round trip");
    changed_settings
}

/// `update_agent_settings` changes one field, keeps the rest and is announced.
async fn update_settings(
    store: &dyn HostStore,
    probe: &mut EventProbe,
    changed_settings: AgentSettings,
) {
    let updated = store
        .update_agent_settings(Box::new(|settings| settings.approval_timeout_secs = 45))
        .await;
    let updated = ok(updated, "host_store: update_agent_settings");
    probe
        .expect("host_store: AgentSettingsChanged after an update", |e| {
            matches!(e, CoreEvent::AgentSettingsChanged)
        })
        .await;
    let expected = AgentSettings {
        approval_timeout_secs: 45,
        ..changed_settings
    };
    assert_eq!(
        updated, expected,
        "{SUITE}: update_agent_settings keeps the rest"
    );
    let read = ok(store.agent_settings().await, "host_store: agent_settings");
    assert_eq!(read, expected, "{SUITE}: an update is saved");
}

/// Two updates at once both land.
async fn concurrent_updates(store: &dyn HostStore) {
    let add = |path: &'static str| -> AgentSettingsChange {
        Box::new(move |settings| settings.sensitive_paths.push(path.to_owned()))
    };
    let (first, second) = tokio::join!(
        store.update_agent_settings(add("/conformance/a")),
        store.update_agent_settings(add("/conformance/b")),
    );
    ok(first, "host_store: update_agent_settings at once");
    ok(second, "host_store: update_agent_settings at once");
    let read = ok(store.agent_settings().await, "host_store: agent_settings");
    for path in ["/conformance/a", "/conformance/b"] {
        assert!(
            read.sensitive_paths.iter().any(|p| p == path),
            "{SUITE}: concurrent updates both land: {path} missing"
        );
    }
}
