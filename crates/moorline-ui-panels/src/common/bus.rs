//! Listening to the core event bus from a view.

use gpui::{AsyncWindowContext, Context, Task, WeakEntity, Window};
use moorline_api::core::Core;
use moorline_api::event::CoreEvent;
use tokio::sync::broadcast::error::RecvError;

/// What a view hears from the bus.
pub enum BusEvent {
    Core(CoreEvent),
    /// Events were missed (`Lagged`): reload from `list()` / `sessions()` / the stores.
    Resync,
}

/// Hands every bus event to `on_event` on the UI thread until the view, its window or the bus
/// goes away. Keep the task in the view: dropping it stops listening.
pub fn listen<V: 'static>(
    core: &Core,
    window: &Window,
    cx: &mut Context<V>,
    on_event: impl Fn(&mut V, BusEvent, &mut Window, &mut Context<V>) + 'static,
) -> Task<()> {
    let mut events = core.events.subscribe();
    cx.spawn_in(
        window,
        async move |view: WeakEntity<V>, cx: &mut AsyncWindowContext| {
            loop {
                let event = match events.recv().await {
                    Ok(event) => BusEvent::Core(event),
                    Err(RecvError::Lagged(_)) => BusEvent::Resync,
                    Err(RecvError::Closed) => return,
                };
                let delivered =
                    view.update_in(cx, |view, window, cx| on_event(view, event, window, cx));
                if delivered.is_err() {
                    return;
                }
            }
        },
    )
}
