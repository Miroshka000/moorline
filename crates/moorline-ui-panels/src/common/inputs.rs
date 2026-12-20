//! Reacting to text fields.

use gpui::{Context, Entity, Subscription, Window};
use gpui_component::input::{InputEvent, InputState};

/// Calls `then` when Enter is pressed in `input`. Keep the subscription in the view.
pub fn on_enter<V: 'static>(
    input: &Entity<InputState>,
    window: &mut Window,
    cx: &mut Context<V>,
    then: impl Fn(&mut V, &Entity<InputState>, &mut Window, &mut Context<V>) + 'static,
) -> Subscription {
    cx.subscribe_in(
        input,
        window,
        move |view, input, event: &InputEvent, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                then(view, input, window, cx);
            }
        },
    )
}
