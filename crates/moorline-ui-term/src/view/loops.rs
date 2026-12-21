//! Long-lived tasks of a view: redraw after output (at most once per frame), core events
//! (session state, settings) and the cursor blink.

use super::TerminalView;
use gpui::{Context, Task, Window};
use moorline_api::event::CoreEvent;
use std::time::Duration;
use tokio::sync::broadcast::error::RecvError;

/// Shortest time between two redraws caused by output.
const REDRAW_INTERVAL: Duration = Duration::from_millis(8);
/// Half period of the cursor blink.
const BLINK_INTERVAL: Duration = Duration::from_millis(530);

impl TerminalView {
    pub(super) fn spawn_loops(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let loops = [
            self.output_loop(window, cx),
            self.core_event_loop(window, cx),
            Self::blink_loop(window, cx),
        ];
        self._tasks.extend(loops);
    }

    /// Redraws after output, at most once per [`REDRAW_INTERVAL`].
    fn output_loop(&self, window: &mut Window, cx: &mut Context<Self>) -> Task<()> {
        let wake = self.wake.clone();
        cx.spawn_in(window, async move |this, cx| {
            loop {
                wake.notified().await;
                let update = this.update_in(cx, |this, window, cx| this.after_output(window, cx));
                if update.is_err() {
                    break;
                }
                cx.background_executor().timer(REDRAW_INTERVAL).await;
            }
        })
    }

    /// Session state and settings from the core event bus; resyncs after missed events.
    fn core_event_loop(&self, window: &mut Window, cx: &mut Context<Self>) -> Task<()> {
        let mut events = self.core.events.subscribe();
        cx.spawn_in(window, async move |this, cx| {
            loop {
                let update = match events.recv().await {
                    Ok(event @ (CoreEvent::SessionState { .. } | CoreEvent::SettingsChanged)) => {
                        this.update_in(cx, |this, window, cx| this.on_core_event(event, window, cx))
                    }
                    Ok(_) => continue,
                    Err(RecvError::Lagged(missed)) => {
                        tracing::debug!(missed, "terminal missed core events, resyncing");
                        this.update_in(cx, |this, window, cx| this.resync(window, cx))
                    }
                    Err(RecvError::Closed) => break,
                };
                if update.is_err() {
                    break;
                }
            }
        })
    }

    fn blink_loop(window: &mut Window, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(BLINK_INTERVAL).await;
                if this.update(cx, |this, cx| this.blink(cx)).is_err() {
                    break;
                }
            }
        })
    }

    fn on_core_event(&mut self, event: CoreEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            CoreEvent::SettingsChanged => {
                self.draw.font = None;
                cx.notify();
            }
            CoreEvent::SessionState { session, state, .. } if Some(session) == self.session() => {
                self.session_changed(state, window, cx);
            }
            _ => {}
        }
    }

    /// After missed events: settings again, the session state as the manager has it now.
    fn resync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.draw.font = None;
        if let Some(state) = self.current_session_state() {
            self.session_changed(state, window, cx);
        }
        cx.notify();
    }

    fn blink(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.typed_since_blink) {
            return;
        }
        let blinking = self
            .draw
            .snapshot
            .as_ref()
            .is_some_and(|snapshot| snapshot.cursor.blinking);
        if self.focused && blinking {
            self.blink_on = !self.blink_on;
            cx.notify();
        } else if !self.blink_on {
            self.blink_on = true;
            cx.notify();
        }
    }

    /// Shows the cursor right away (after input), and for a whole beat of its blinking at least.
    pub(super) fn keep_cursor_visible(&mut self) {
        self.blink_on = true;
        self.typed_since_blink = true;
    }
}
