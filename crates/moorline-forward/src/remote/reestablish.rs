use super::request::{cancel_listener, request_listener};
use super::runner::Runner;
use crate::session::{Link, RunEnd, SessionPhase};
use moorline_api::forward::ForwardState;
use moorline_api::ssh::RemoteForwardListener;
use moorline_api::{KError, KResult};
use tokio::sync::oneshot;
use tracing::{debug, info, warn};

impl Runner {
    /// Asks the server to listen again once the session is up. A refusal is retried with
    /// backoff: after a drop the server may hold the port for the dead connection a while.
    pub(super) async fn reestablish(
        &mut self,
        stop: &mut oneshot::Receiver<()>,
    ) -> Result<RemoteForwardListener, RunEnd> {
        let mut wait_first = self.lost_on_the_same_connection();
        loop {
            if wait_first {
                self.pause(stop).await?;
            }
            self.generation = self.wait_up(stop).await?;
            let attempt = tokio::select! {
                _ = &mut *stop => return Err(RunEnd::Stopped),
                attempt = self.request_again() => attempt,
            };
            match attempt {
                Ok(listener) => {
                    self.listening(&listener);
                    return Ok(listener);
                }
                Err(error) => self.refused(&error),
            }
            wait_first = true;
        }
    }

    /// The session is up on the connection the listener belonged to: the listener went away on
    /// its own, and asking again right away could spin.
    fn lost_on_the_same_connection(&self) -> bool {
        let phase = self.tunnel.phase().borrow();
        phase.link == Link::Up && phase.generation == self.generation
    }

    /// Waits until the session is up; returns its generation.
    async fn wait_up(&mut self, stop: &mut oneshot::Receiver<()>) -> Result<u64, RunEnd> {
        let phase = tokio::select! {
            _ = &mut *stop => return Err(RunEnd::Stopped),
            phase = self.tunnel.phase_mut().wait_for(|phase| phase.link != Link::Down) => {
                phase.map(|phase| phase.clone())
            }
        };
        match phase {
            Err(_) => Err(RunEnd::Stopped),
            Ok(SessionPhase {
                link: Link::Ended(reason),
                ..
            }) => Err(RunEnd::SessionEnded(reason)),
            Ok(phase) => Ok(phase.generation),
        }
    }

    async fn pause(&mut self, stop: &mut oneshot::Receiver<()>) -> Result<(), RunEnd> {
        let delay = self.backoff.next_delay();
        tokio::select! {
            _ = &mut *stop => Err(RunEnd::Stopped),
            () = tokio::time::sleep(delay) => Ok(()),
        }
    }

    /// `tcpip-forward` again, on the same port; on any port when the spec left the port open
    /// and the old one is taken. A listener the session manager may still keep for the old
    /// connection is cancelled first.
    async fn request_again(&self) -> KResult<RemoteForwardListener> {
        let (sessions, session) = (self.tunnel.sessions(), self.tunnel.session());
        cancel_listener(sessions, session, &self.bind_addr, self.bound_port).await;
        let port = if self.asked_port == 0 {
            self.bound_port
        } else {
            self.asked_port
        };
        match request_listener(sessions, session, &self.bind_addr, port).await {
            Err(error) if self.asked_port == 0 => {
                debug!(%error, port, "the old port is taken; asking for any port");
                request_listener(sessions, session, &self.bind_addr, 0).await
            }
            requested => requested,
        }
    }

    fn listening(&mut self, listener: &RemoteForwardListener) {
        self.bound_port = listener.bound_port;
        self.backoff.reset();
        info!(port = self.bound_port, "the server listens again");
        self.reporter.set(ForwardState::Listening {
            bound_port: self.bound_port,
        });
    }

    fn refused(&self, error: &KError) {
        warn!(%error, port = self.bound_port, "the server did not listen again; retrying");
        self.reporter.set(ForwardState::Failed {
            error: format!(
                "the server does not listen on port {} again: {error}",
                self.bound_port
            ),
        });
    }
}
