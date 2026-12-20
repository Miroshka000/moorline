use super::WAIT;
use moorline_api::event::CoreEvent;
use tokio::sync::broadcast::{self, error::RecvError, error::TryRecvError};

/// Listens on the core bus from the moment it is created.
pub struct EventProbe {
    rx: broadcast::Receiver<CoreEvent>,
}

impl EventProbe {
    pub fn new(events: &broadcast::Sender<CoreEvent>) -> Self {
        Self {
            rx: events.subscribe(),
        }
    }

    /// The next event matching `wanted`; panics with `what` after [`WAIT`].
    pub async fn expect(&mut self, what: &str, wanted: impl Fn(&CoreEvent) -> bool) -> CoreEvent {
        let found = tokio::time::timeout(WAIT, async {
            loop {
                match self.rx.recv().await {
                    Ok(event) if wanted(&event) => return event,
                    Ok(_) | Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => panic!("{what}: the event bus closed"),
                }
            }
        })
        .await;
        match found {
            Ok(event) => event,
            Err(_) => panic!("{what}: no such event within {WAIT:?}"),
        }
    }

    /// Everything received so far, without waiting.
    pub fn drain(&mut self) -> Vec<CoreEvent> {
        let mut events = Vec::new();
        loop {
            match self.rx.try_recv() {
                Ok(event) => events.push(event),
                Err(TryRecvError::Lagged(_)) => {}
                Err(TryRecvError::Empty | TryRecvError::Closed) => return events,
            }
        }
    }
}
