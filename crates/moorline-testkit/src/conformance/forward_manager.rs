//! `forward_manager`: rules: `open` returns an id that `list` shows with its spec and reaches
//! `Listening` with a real port (port 0 picks one) and a `ForwardState` event; `close` removes it
//! from `list` with a `Stopped` event, and a second `close` is `NotFound`; a forward closes
//! itself at `expires_at`; `expires_at` in the past is `Invalid`; an unknown host `NotFound`.

use super::{EventProbe, ok};
use chrono::Utc;
use moorline_api::KError;
use moorline_api::event::CoreEvent;
use moorline_api::forward::{ForwardInfo, ForwardKind, ForwardManager, ForwardSpec, ForwardState};
use moorline_api::ids::{ForwardId, HostId};
use std::time::Duration;
use tokio::sync::broadcast;

const SUITE: &str = "forward_manager";
/// Lifetime of the self-closing forward.
const SHORT_TTL: Duration = Duration::from_secs(2);
/// A port nothing listens on: forwards to it still open, connections through them fail.
const DISCARD_PORT: u16 = 9;

pub struct ForwardFixture<'a> {
    pub manager: &'a dyn ForwardManager,
    pub events: &'a broadcast::Sender<CoreEvent>,
    /// A host the manager can reach (it connects when needed).
    pub host: HostId,
}

fn spec(host: HostId, kind: ForwardKind) -> ForwardSpec {
    ForwardSpec {
        host,
        kind,
        auto_start: false,
        label: Some("conformance".into()),
        created_by: Some("conformance-client".into()),
        expires_at: None,
    }
}

fn loopback_local() -> ForwardKind {
    ForwardKind::Local {
        bind_addr: "127.0.0.1".into(),
        bind_port: 0,
        target_host: "127.0.0.1".into(),
        target_port: DISCARD_PORT,
    }
}

/// Runs the `forward_manager` suite.
pub async fn forward_manager(fx: &ForwardFixture<'_>) {
    let kinds = [
        loopback_local(),
        ForwardKind::Dynamic {
            bind_addr: "127.0.0.1".into(),
            bind_port: 0,
        },
        ForwardKind::Remote {
            bind_addr: "127.0.0.1".into(),
            bind_port: 0,
            target_host: "127.0.0.1".into(),
            target_port: DISCARD_PORT,
        },
    ];
    for kind in kinds {
        open_and_close(fx, kind).await;
    }
    expiry(fx).await;
    let mut late = spec(fx.host, loopback_local());
    late.expires_at = Some(Utc::now() - chrono::Duration::seconds(1));
    expect_err!(
        fx.manager.open(late).await,
        KError::Invalid(_),
        "{SUITE}: expires_at in the past"
    );
    let stranger = spec(HostId::new(), loopback_local());
    expect_err!(
        fx.manager.open(stranger).await,
        KError::NotFound(_),
        "{SUITE}: an unknown host"
    );
}

async fn open_and_close(fx: &ForwardFixture<'_>, kind: ForwardKind) {
    let mut probe = EventProbe::new(fx.events);
    let id = ok(
        fx.manager.open(spec(fx.host, kind.clone())).await,
        "forward_manager: open",
    );
    let bound_port = listening_port(&mut probe, id).await;
    assert_ne!(bound_port, 0, "{SUITE}: port 0 gets a real port ({kind:?})");
    let info =
        listed(fx.manager, id).unwrap_or_else(|| panic!("{SUITE}: list() has the new forward"));
    assert_eq!(info.spec.kind, kind, "{SUITE}: the spec is kept");
    assert_eq!(info.spec.created_by.as_deref(), Some("conformance-client"));
    assert_eq!(info.spec.label.as_deref(), Some("conformance"));
    assert_eq!(
        info.state,
        ForwardState::Listening { bound_port },
        "{SUITE}: list() shows the state"
    );

    ok(fx.manager.close(id).await, "forward_manager: close");
    probe
        .expect("forward_manager: Stopped event", |e| {
            matches!(e, CoreEvent::ForwardState { forward, state: ForwardState::Stopped } if *forward == id)
        })
        .await;
    assert!(
        listed(fx.manager, id).is_none(),
        "{SUITE}: a closed forward leaves list()"
    );
    expect_err!(
        fx.manager.close(id).await,
        KError::NotFound(_),
        "{SUITE}: close twice"
    );
}

async fn expiry(fx: &ForwardFixture<'_>) {
    let mut probe = EventProbe::new(fx.events);
    let mut short = spec(fx.host, loopback_local());
    let ttl =
        chrono::Duration::from_std(SHORT_TTL).unwrap_or_else(|_| chrono::Duration::seconds(2));
    short.expires_at = Some(Utc::now() + ttl);
    let id = ok(
        fx.manager.open(short).await,
        "forward_manager: open with expires_at",
    );
    probe
        .expect("forward_manager: a forward closes itself at expires_at", |e| {
            matches!(e, CoreEvent::ForwardState { forward, state: ForwardState::Stopped } if *forward == id)
        })
        .await;
    assert!(
        listed(fx.manager, id).is_none(),
        "{SUITE}: an expired forward leaves list()"
    );
}

/// Waits for the `Listening` event of `id`; returns the bound port.
async fn listening_port(probe: &mut EventProbe, id: ForwardId) -> u16 {
    let event = probe
        .expect("forward_manager: Listening event", |e| {
            matches!(e, CoreEvent::ForwardState { forward, state: ForwardState::Listening { .. } } if *forward == id)
        })
        .await;
    match event {
        CoreEvent::ForwardState {
            state: ForwardState::Listening { bound_port },
            ..
        } => bound_port,
        other => panic!("{SUITE}: expected Listening, got {other:?}"),
    }
}

fn listed(manager: &dyn ForwardManager, id: ForwardId) -> Option<ForwardInfo> {
    manager.list().into_iter().find(|info| info.id == id)
}
