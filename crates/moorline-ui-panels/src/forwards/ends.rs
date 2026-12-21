//! The two ends of a forward: this computer and the server's side.

use super::rows::ForwardRow;
use crate::look::{LineState, Towards};
use moorline_api::forward::{ForwardKind, ForwardState};

/// A forward as it is drawn: this computer on the left, the server's side on the right, whoever
/// of them listens.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Ends {
    pub here: String,
    /// `None` for SOCKS: every program names its own address.
    pub there: Option<String>,
    /// Where the connections go.
    pub towards: Towards,
}

impl Ends {
    /// The ends of `row`; a running forward shows the port it really listens on.
    pub fn of(row: &ForwardRow) -> Self {
        let listens = |address: &str, port: u16| {
            let bound = match row.live.as_ref().map(|live| &live.state) {
                Some(ForwardState::Listening { bound_port }) => *bound_port,
                _ => port,
            };
            endpoint(address, bound)
        };
        match &row.spec.kind {
            ForwardKind::Local {
                bind_addr,
                bind_port,
                target_host,
                target_port,
            } => Self {
                here: listens(bind_addr, *bind_port),
                there: Some(endpoint(target_host, *target_port)),
                towards: Towards::End,
            },
            ForwardKind::Remote {
                bind_addr,
                bind_port,
                target_host,
                target_port,
            } => Self {
                here: endpoint(target_host, *target_port),
                there: Some(listens(bind_addr, *bind_port)),
                towards: Towards::Start,
            },
            ForwardKind::Dynamic {
                bind_addr,
                bind_port,
            } => Self {
                here: listens(bind_addr, *bind_port),
                there: None,
                towards: Towards::End,
            },
        }
    }
}

/// The shape of a forward's rope: what a host's line shows for a session.
pub(super) fn line_state(row: &ForwardRow) -> LineState {
    match row.live.as_ref().map(|live| &live.state) {
        Some(ForwardState::Listening { .. }) => LineState::Live,
        Some(ForwardState::Starting) => LineState::Busy,
        Some(ForwardState::Failed { .. }) => LineState::Down,
        Some(ForwardState::Stopped) | None => LineState::Idle,
    }
}

/// `127.0.0.1:5432`, `[::1]:5432`; port 0, "any free one", is a star.
fn endpoint(address: &str, port: u16) -> String {
    let port = match port {
        0 => "*".to_owned(),
        port => port.to_string(),
    };
    if address.contains(':') {
        format!("[{address}]:{port}")
    } else {
        format!("{address}:{port}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::forward::{ForwardInfo, ForwardSpec};
    use moorline_api::ids::{ForwardId, HostId};

    fn row(kind: ForwardKind, state: Option<ForwardState>) -> ForwardRow {
        let spec = ForwardSpec {
            host: HostId::new(),
            kind,
            auto_start: false,
            label: None,
            created_by: None,
            expires_at: None,
        };
        let live = state.map(|state| ForwardInfo {
            id: ForwardId::new(),
            spec: spec.clone(),
            state,
            active_connections: 0,
            bytes_in: 0,
            bytes_out: 0,
        });
        ForwardRow {
            saved: None,
            live,
            spec,
        }
    }

    #[test]
    fn this_computer_is_on_the_left_whoever_listens() {
        let local = ForwardKind::Local {
            bind_addr: "127.0.0.1".into(),
            bind_port: 15432,
            target_host: "db".into(),
            target_port: 5432,
        };
        let ends = Ends::of(&row(local, None));
        assert_eq!(ends.here, "127.0.0.1:15432");
        assert_eq!(ends.there.as_deref(), Some("db:5432"));
        assert_eq!(ends.towards, Towards::End);
        let remote = ForwardKind::Remote {
            bind_addr: "0.0.0.0".into(),
            bind_port: 8080,
            target_host: "::1".into(),
            target_port: 3000,
        };
        let ends = Ends::of(&row(remote, None));
        assert_eq!(ends.here, "[::1]:3000");
        assert_eq!(ends.there.as_deref(), Some("0.0.0.0:8080"));
        assert_eq!(ends.towards, Towards::Start);
    }

    #[test]
    fn a_free_port_is_a_star_until_the_forward_listens() {
        let socks = || ForwardKind::Dynamic {
            bind_addr: "127.0.0.1".into(),
            bind_port: 0,
        };
        let stopped = Ends::of(&row(socks(), None));
        assert_eq!(
            (stopped.here.as_str(), stopped.there),
            ("127.0.0.1:*", None)
        );
        let listening = ForwardState::Listening { bound_port: 49152 };
        let running = Ends::of(&row(socks(), Some(listening)));
        assert_eq!(running.here, "127.0.0.1:49152");
    }
}
