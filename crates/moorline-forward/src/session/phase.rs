use moorline_api::event::SessionState;
use tokio::sync::watch;

/// Whether a session can carry channels now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Link {
    Up,
    /// Reconnecting: channels of the old connection are gone, new ones wait or fail.
    Down,
    /// The session ended for good; the text says why (it becomes the forward's error).
    Ended(String),
}

/// What runners watch about their session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SessionPhase {
    pub(crate) link: Link,
    /// Grows each time the session is up again after `Reconnecting`: the server forgot every
    /// `tcpip-forward` of an older generation.
    pub(crate) generation: u64,
}

/// Why a runner returned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RunEnd {
    /// `close`, expiry, or the manager is gone.
    Stopped,
    /// The session ended; the forward fails with this text.
    SessionEnded(String),
}

impl SessionPhase {
    /// The phase of a session that is in `state` now (`None`: the session is gone).
    pub(crate) fn from_state(state: Option<&SessionState>) -> Self {
        let link = match state {
            Some(SessionState::Connected) => Link::Up,
            Some(SessionState::Disconnected { reason }) => Link::Ended(ended(reason.as_deref())),
            None => Link::Ended(ended(None)),
            Some(_) => Link::Down,
        };
        Self {
            link,
            generation: 0,
        }
    }

    /// The phase after `state` arrives; `None` when it changes nothing. `Connecting` and
    /// `Authenticating` belong to the first connect, which is over before a forward watches.
    pub(crate) fn next(&self, state: &SessionState) -> Option<Self> {
        let link = match (&self.link, state) {
            (Link::Ended(_), _) => return None,
            (Link::Down, SessionState::Connected) => {
                return Some(Self {
                    link: Link::Up,
                    generation: self.generation + 1,
                });
            }
            (Link::Up, SessionState::Reconnecting { .. }) => Link::Down,
            (_, SessionState::Disconnected { reason }) => Link::Ended(ended(reason.as_deref())),
            _ => return None,
        };
        Some(Self {
            link,
            generation: self.generation,
        })
    }
}

fn ended(reason: Option<&str>) -> String {
    match reason {
        Some(reason) => format!("the SSH session ended: {reason}"),
        None => "the SSH session ended".to_owned(),
    }
}

/// Resolves once the session has ended (also when it had ended before this was called).
/// [`RunEnd::Stopped`] when nobody publishes phases any more (the manager is gone).
pub(crate) async fn session_ended(phase: &mut watch::Receiver<SessionPhase>) -> RunEnd {
    loop {
        if let Link::Ended(reason) = &phase.borrow_and_update().link {
            return RunEnd::SessionEnded(reason.clone());
        }
        if phase.changed().await.is_err() {
            return RunEnd::Stopped;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn up(generation: u64) -> SessionPhase {
        SessionPhase {
            link: Link::Up,
            generation,
        }
    }

    #[test]
    fn a_reconnect_bumps_the_generation() {
        let down = up(0)
            .next(&SessionState::Reconnecting { attempt: 1 })
            .unwrap();
        assert_eq!(down.link, Link::Down);
        assert_eq!(down.next(&SessionState::Reconnecting { attempt: 2 }), None);
        assert_eq!(down.next(&SessionState::Connected), Some(up(1)));
        assert_eq!(up(1).next(&SessionState::Connected), None);
    }

    #[test]
    fn connecting_and_authenticating_change_nothing() {
        for state in [
            SessionState::Connecting { via_jump: None },
            SessionState::Authenticating,
        ] {
            assert_eq!(up(3).next(&state), None);
        }
    }

    #[test]
    fn disconnected_ends_for_good() {
        let ended = up(0)
            .next(&SessionState::Disconnected {
                reason: Some("idle".into()),
            })
            .unwrap();
        assert_eq!(
            ended.link,
            Link::Ended("the SSH session ended: idle".into())
        );
        assert_eq!(ended.next(&SessionState::Connected), None);
    }

    #[test]
    fn the_first_phase_comes_from_the_current_state() {
        assert_eq!(
            SessionPhase::from_state(Some(&SessionState::Connected)),
            up(0)
        );
        let reconnecting = SessionState::Reconnecting { attempt: 1 };
        assert_eq!(
            SessionPhase::from_state(Some(&reconnecting)).link,
            Link::Down
        );
        assert!(matches!(
            SessionPhase::from_state(None).link,
            Link::Ended(_)
        ));
    }

    #[tokio::test]
    async fn session_ended_sees_an_end_that_came_first() {
        let (tx, mut rx) = watch::channel(up(0));
        tx.send_replace(SessionPhase {
            link: Link::Ended("gone".into()),
            generation: 0,
        });
        assert_eq!(
            session_ended(&mut rx).await,
            RunEnd::SessionEnded("gone".into())
        );
        drop(tx);
        let (tx, mut rx) = watch::channel(up(0));
        drop(tx);
        assert_eq!(session_ended(&mut rx).await, RunEnd::Stopped);
    }
}
