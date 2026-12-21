use gpui::{Context, EventEmitter, Task};
use moorline_api::core::Core;
use moorline_api::event::CoreEvent;
use tokio::sync::broadcast::error::RecvError;

/// What views hear from the core bus.
#[derive(Debug, Clone)]
pub enum HubEvent {
    Core(CoreEvent),
    /// Events were dropped (the bus overflowed): reload what you show from the stores.
    Resync,
}

/// Re-emits the core event bus on the UI thread: views subscribe with `cx.subscribe`.
pub struct EventHub {
    _listener: Task<()>,
}

impl EventEmitter<HubEvent> for EventHub {}

impl EventHub {
    /// Starts re-emitting `core`'s events.
    pub fn new(core: &Core, cx: &mut Context<Self>) -> Self {
        let mut bus = core.events.subscribe();
        let listener = cx.spawn(async move |hub, cx| {
            loop {
                let event = match bus.recv().await {
                    Ok(event) => HubEvent::Core(event),
                    Err(RecvError::Lagged(_)) => HubEvent::Resync,
                    Err(RecvError::Closed) => break,
                };
                if hub.update(cx, |_, cx| cx.emit(event)).is_err() {
                    break;
                }
            }
        });
        Self {
            _listener: listener,
        }
    }
}
