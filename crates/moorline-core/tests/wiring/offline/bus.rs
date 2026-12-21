//! One event bus: what the vault, the stores and the settings publish reaches `Core::events`.

use crate::support::{MASTER, Rig, secret};
use chrono::Utc;
use moorline_api::event::{CoreEvent, EVENT_BUS_CAPACITY};
use moorline_api::model::{AuditOutcome, NewAuditEntry};
use moorline_api::settings::ThemeMode;
use moorline_testkit::conformance::EventProbe;
use moorline_testkit::fixtures::new_host;

#[tokio::test]
async fn the_stores_and_the_settings_announce_on_the_core_bus() {
    let (_rig, core) = Rig::unlocked().await;
    let mut probe = EventProbe::new(&core.events);
    core.hosts
        .upsert_host(new_host("web-1", "10.0.0.5"))
        .await
        .unwrap();
    probe
        .expect("HostsChanged", |e| matches!(e, CoreEvent::HostsChanged))
        .await;

    let mut settings = core.settings.get();
    settings.theme = ThemeMode::Dark;
    core.settings.update(settings).await.unwrap();
    probe
        .expect("SettingsChanged", |e| {
            matches!(e, CoreEvent::SettingsChanged)
        })
        .await;

    core.audit.append(audit_entry()).await.unwrap();
    probe
        .expect("AuditAppended", |e| {
            matches!(e, CoreEvent::AuditAppended(_))
        })
        .await;

    core.vault.lock().await.unwrap();
    probe
        .expect("VaultLocked", |e| matches!(e, CoreEvent::VaultLocked))
        .await;
    core.vault.unlock(secret(MASTER), true).await.unwrap();
    probe
        .expect("VaultUnlocked", |e| matches!(e, CoreEvent::VaultUnlocked))
        .await;
}

#[tokio::test]
async fn the_bus_keeps_the_planned_capacity() {
    let (_rig, core) = Rig::unlocked().await;
    let mut late = core.events.subscribe();
    for _ in 0..=EVENT_BUS_CAPACITY {
        let _receivers = core.events.send(CoreEvent::HostsChanged);
    }
    // One event more than the capacity: the oldest one is gone, the subscriber lags by one.
    let lagged = late.try_recv();
    assert!(
        matches!(
            lagged,
            Err(tokio::sync::broadcast::error::TryRecvError::Lagged(1))
        ),
        "{lagged:?}"
    );
}

fn audit_entry() -> NewAuditEntry {
    NewAuditEntry {
        at: Utc::now(),
        client: "i1-test".into(),
        tool: "hosts_list".into(),
        hosts: Vec::new(),
        args_summary: "{}".into(),
        outcome: AuditOutcome::Ok,
    }
}
