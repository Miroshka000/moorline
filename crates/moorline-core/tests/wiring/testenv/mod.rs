//! Against the docker testenv (`#[ignore = "needs testenv"]`): the scenario of PLAN.md, the
//! conformance suites of the remote traits through the `Core`, the agent on the real backends,
//! headless mode, jump hosts, forwards of every kind and reconnects.

mod agent;
mod forwards;
mod headless;
mod jump;
mod reconnect;
mod scenario;
mod suites;

use moorline_api::event::{CoreEvent, SessionState};
use moorline_api::ids::SessionId;
use std::path::Path;

/// `event` is a state change of `session` that `state` accepts.
fn session_is(
    event: &CoreEvent,
    session: SessionId,
    state: impl Fn(&SessionState) -> bool,
) -> bool {
    matches!(event, CoreEvent::SessionState { session: id, state: s, .. } if *id == session && state(s))
}

/// A local path as `Endpoint::Local` takes it.
fn path_text(path: &Path) -> String {
    path.to_str().expect("a UTF-8 temp path").to_owned()
}
