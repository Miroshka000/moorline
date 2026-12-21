//! Starting a forward from the panel without running a saved one twice.
//!
//! `ForwardManager::open` always lists a new id, and opening connects the host, which makes the
//! manager start the host's saved `auto_start` forwards under their saved ids. So a saved
//! `auto_start` forward of a host that is not online is started by connecting the host and
//! letting the manager start it; everything else goes through `open`. The API has no `open`
//! under a given id (see `docs/interface-requests/R3-panels.md`).

use crate::common::Notice;
use moorline_api::core::Core;
use moorline_api::event::{CoreEvent, SessionState};
use moorline_api::forward::ForwardSpec;
use moorline_api::forward::ForwardState;
use moorline_api::ids::{ForwardId, HostId};
use moorline_api::ssh::ConnectOptions;
use moorline_api::{KError, KResult};
use std::time::Duration;
use tokio::sync::broadcast::{self, error::RecvError};
use tokio::time::{Instant, timeout_at};

/// How long the manager may take to list a saved forward after its host connected; without a
/// sign of it the forward is opened instead.
const AUTOSTART_NOTICE: Duration = Duration::from_secs(3);
/// How long a listed saved forward may take to listen or fail; after that the row shows it.
const AUTOSTART_SETTLE: Duration = Duration::from_secs(30);

/// Why a forward did not start.
#[derive(Debug)]
pub(super) enum StartError {
    /// A core call failed.
    Core(KError),
    /// The manager listed the forward as `Failed` with this reason.
    Failed(String),
}

impl StartError {
    pub(super) fn notice(&self) -> Notice {
        match self {
            StartError::Core(error) => Notice::error(error),
            StartError::Failed(reason) => Notice::error_text(reason.clone()),
        }
    }
}

impl From<KError> for StartError {
    fn from(error: KError) -> Self {
        StartError::Core(error)
    }
}

/// Starts `spec`, saved as `saved` if it is in the vault, in place of `previous` (the row's
/// earlier instance); returns once it listens or failed.
pub(super) async fn start_forward(
    core: &Core,
    saved: Option<ForwardId>,
    previous: Option<ForwardId>,
    spec: ForwardSpec,
) -> Result<(), StartError> {
    for id in [previous, saved].into_iter().flatten() {
        close_failed(core, id).await?;
    }
    if let Some(id) = saved
        && spec.auto_start
        && !host_online(core, spec.host)
        && autostart(core, id, &spec).await?
    {
        return Ok(());
    }
    core.forwards.open(spec).await?;
    Ok(())
}

/// A forward that failed stays listed under its id: it goes before starting it again.
async fn close_failed(core: &Core, id: ForwardId) -> KResult<()> {
    let failed = core
        .forwards
        .list()
        .iter()
        .any(|info| info.id == id && matches!(info.state, ForwardState::Failed { .. }));
    if !failed {
        return Ok(());
    }
    match core.forwards.close(id).await {
        // Closed in the meantime (by the manager's own autostart, say).
        Ok(()) | Err(KError::NotFound(_)) => Ok(()),
        Err(error) => Err(error),
    }
}

/// Whether `host` has a live session, so connecting it starts nothing saved.
fn host_online(core: &Core, host: HostId) -> bool {
    core.sessions.sessions().iter().any(|info| {
        info.host == host
            && matches!(
                info.state,
                SessionState::Connected | SessionState::Reconnecting { .. }
            )
    })
}

/// Connects the host so the manager starts saved forward `id`; `false` when it was not listed
/// in time (an older manager, or a spec it refused), so the caller opens it instead.
async fn autostart(core: &Core, id: ForwardId, spec: &ForwardSpec) -> Result<bool, StartError> {
    let events = core.events.subscribe();
    let options = ConnectOptions {
        reuse: true,
        ..ConnectOptions::default()
    };
    // Held until the forward settles: it takes a lease of its own once it listens.
    let _lease = core.sessions.connect(spec.host, options).await?;
    let state = settled_state(core, id, events).await;
    match state {
        None => Ok(false),
        Some(ForwardState::Failed { error }) => Err(StartError::Failed(error)),
        Some(_) => Ok(true),
    }
}

/// The state of forward `id` once it listens, failed or stopped; the last one seen at the
/// deadline; `None` if it never showed up.
async fn settled_state(
    core: &Core,
    id: ForwardId,
    mut events: broadcast::Receiver<CoreEvent>,
) -> Option<ForwardState> {
    let started = Instant::now();
    let mut seen = listed_state(core, id);
    loop {
        if seen.as_ref().is_some_and(is_settled) {
            return seen;
        }
        let window = if seen.is_some() {
            AUTOSTART_SETTLE
        } else {
            AUTOSTART_NOTICE
        };
        match timeout_at(started + window, events.recv()).await {
            Err(_elapsed) => return seen,
            Ok(Ok(CoreEvent::ForwardState { forward, state })) if forward == id => {
                seen = Some(state)
            }
            Ok(Ok(_)) => {}
            Ok(Err(RecvError::Lagged(_))) => seen = listed_state(core, id),
            Ok(Err(RecvError::Closed)) => return listed_state(core, id),
        }
    }
}

fn listed_state(core: &Core, id: ForwardId) -> Option<ForwardState> {
    (core.forwards.list().into_iter())
        .find(|info| info.id == id)
        .map(|info| info.state)
}

fn is_settled(state: &ForwardState) -> bool {
    !matches!(state, ForwardState::Starting)
}
