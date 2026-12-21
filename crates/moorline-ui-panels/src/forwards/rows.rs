//! One list from saved forwards (vault) and running ones (forward manager).

use moorline_api::forward::{ForwardInfo, ForwardKind, ForwardSpec, ForwardState};
use moorline_api::ids::{ForwardId, HostId};

/// A forward as the panel shows it: saved, running, or both.
#[derive(Debug, Clone)]
pub struct ForwardRow {
    /// Id in the vault; `None` for a forward that only runs (an agent's, or opened unsaved).
    pub saved: Option<ForwardId>,
    pub live: Option<ForwardInfo>,
    pub spec: ForwardSpec,
}

impl ForwardRow {
    /// The host the forward goes through.
    pub fn host(&self) -> HostId {
        self.spec.host
    }

    /// Listening or starting: "Stop" applies, "Start" does not.
    pub fn is_running(&self) -> bool {
        self.live.as_ref().is_some_and(|live| {
            matches!(
                live.state,
                ForwardState::Starting | ForwardState::Listening { .. }
            )
        })
    }
}

/// Saved forwards in vault order, each with its running instance (same id, or else the same host
/// and kind), then forwards that run without being saved.
pub fn merge(saved: Vec<(ForwardId, ForwardSpec)>, live: Vec<ForwardInfo>) -> Vec<ForwardRow> {
    let mut unmatched: Vec<Option<ForwardInfo>> = live.into_iter().map(Some).collect();
    let mut rows: Vec<ForwardRow> = saved
        .into_iter()
        .map(|(id, spec)| {
            let by_id = unmatched
                .iter()
                .position(|live| live.as_ref().is_some_and(|live| live.id == id));
            let by_spec = || {
                unmatched.iter().position(|live| {
                    live.as_ref()
                        .is_some_and(|live| same_forward(&live.spec, &spec))
                })
            };
            let live = by_id
                .or_else(by_spec)
                .and_then(|index| unmatched[index].take());
            ForwardRow {
                saved: Some(id),
                live,
                spec,
            }
        })
        .collect();
    rows.extend(unmatched.into_iter().flatten().map(|live| ForwardRow {
        saved: None,
        spec: live.spec.clone(),
        live: Some(live),
    }));
    rows
}

fn same_forward(a: &ForwardSpec, b: &ForwardSpec) -> bool {
    a.host == b.host && a.kind == b.kind
}

/// `L 127.0.0.1:15432 → 127.0.0.1:5432`, `R …`, `D 127.0.0.1:1080`.
pub fn describe(kind: &ForwardKind) -> String {
    match kind {
        ForwardKind::Local {
            bind_addr,
            bind_port,
            target_host,
            target_port,
        } => format!("L {bind_addr}:{bind_port} → {target_host}:{target_port}"),
        ForwardKind::Remote {
            bind_addr,
            bind_port,
            target_host,
            target_port,
        } => format!("R {bind_addr}:{bind_port} → {target_host}:{target_port}"),
        ForwardKind::Dynamic {
            bind_addr,
            bind_port,
        } => format!("D {bind_addr}:{bind_port}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(host: HostId, port: u16) -> ForwardSpec {
        ForwardSpec {
            host,
            kind: ForwardKind::Dynamic {
                bind_addr: "127.0.0.1".into(),
                bind_port: port,
            },
            auto_start: false,
            label: None,
            created_by: None,
            expires_at: None,
        }
    }

    fn live(id: ForwardId, spec: ForwardSpec) -> ForwardInfo {
        ForwardInfo {
            id,
            spec,
            state: ForwardState::Listening { bound_port: 1 },
            active_connections: 0,
            bytes_in: 0,
            bytes_out: 0,
        }
    }

    #[test]
    fn running_forwards_join_their_saved_entry() {
        let host = HostId::new();
        let (a, b) = (ForwardId::new(), ForwardId::new());
        let started_by_hand = ForwardId::new();
        let rows = merge(
            vec![(a, spec(host, 1080)), (b, spec(host, 1081))],
            vec![
                live(started_by_hand, spec(host, 1081)),
                live(a, spec(host, 1080)),
            ],
        );
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].live.as_ref().unwrap().id, a);
        assert_eq!(rows[1].live.as_ref().unwrap().id, started_by_hand);
        assert!(rows.iter().all(ForwardRow::is_running));
    }

    #[test]
    fn unsaved_forwards_come_last_and_stopped_ones_have_no_instance() {
        let host = HostId::new();
        let saved = ForwardId::new();
        let agent = ForwardId::new();
        let mut agent_spec = spec(host, 9000);
        agent_spec.created_by = Some("claude-code".into());
        let rows = merge(
            vec![(saved, spec(host, 1080))],
            vec![live(agent, agent_spec)],
        );
        assert_eq!(rows.len(), 2);
        assert!(rows[0].live.is_none() && !rows[0].is_running());
        assert_eq!(rows[1].saved, None);
        assert_eq!(rows[1].spec.created_by.as_deref(), Some("claude-code"));
    }

    #[test]
    fn descriptions_read_like_ssh_flags() {
        let kind = ForwardKind::Local {
            bind_addr: "127.0.0.1".into(),
            bind_port: 15432,
            target_host: "db".into(),
            target_port: 5432,
        };
        assert_eq!(describe(&kind), "L 127.0.0.1:15432 → db:5432");
    }
}
