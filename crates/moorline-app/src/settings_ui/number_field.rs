use gpui::{
    App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, Subscription, Window, div, px,
};
use gpui_component::Sizable as _;
use gpui_component::input::{InputEvent, InputState, NumberInput};
use moorline_ui_panels::look::CONTROL_HEIGHT;
use std::ops::RangeInclusive;
use std::rc::Rc;

const WIDTH: f32 = 116.;

type OnChange = Rc<dyn Fn(u32, &mut App)>;

/// A whole number within limits, typed or stepped. What is out of the limits while it is being
/// typed is applied as the nearest limit; the field itself is put right when it loses focus.
pub struct NumberField {
    input: Entity<InputState>,
    range: RangeInclusive<u32>,
    /// The value the field was last given or last reported.
    value: u32,
    on_change: OnChange,
    _subscription: Subscription,
}

impl NumberField {
    /// A field for `range` with buttons that move it by `step`; `on_change` gets each new value.
    pub fn new(
        range: RangeInclusive<u32>,
        step: u32,
        on_change: impl Fn(u32, &mut App) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (min, max) = (f64::from(*range.start()), f64::from(*range.end()));
        let value = *range.start();
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(value.to_string())
                .step(f64::from(step))
                .min(min)
                .max(max)
        });
        let subscription = cx.subscribe(&input, Self::on_input);
        Self {
            input,
            range,
            value,
            on_change: Rc::new(on_change),
            _subscription: subscription,
        }
    }

    /// Shows the stored `value` when it is not the one the field already has.
    pub fn show(&mut self, value: u32, window: &mut Window, cx: &mut Context<Self>) {
        if self.value == value {
            return;
        }
        self.value = value;
        let text = SharedString::from(value.to_string());
        self.input
            .update(cx, |input, cx| input.set_value(text, window, cx));
    }

    fn on_input(&mut self, input: Entity<InputState>, event: &InputEvent, cx: &mut Context<Self>) {
        if !matches!(event, InputEvent::Change) {
            return;
        }
        // Half-typed text ("", "-") waits for the next key.
        let Ok(typed) = input.read(cx).value().parse::<u32>() else {
            return;
        };
        let value = typed.clamp(*self.range.start(), *self.range.end());
        if value != self.value {
            self.value = value;
            (self.on_change)(value, cx);
        }
    }
}

impl Render for NumberField {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(WIDTH))
            .child(NumberInput::new(&self.input).small().h(CONTROL_HEIGHT))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{TestAppContext, VisualTestContext};
    use std::cell::RefCell;

    #[gpui::test]
    fn a_number_out_of_the_limits_is_applied_as_the_nearest_one(cx: &mut TestAppContext) {
        cx.update(gpui_component::init);
        let changes: Rc<RefCell<Vec<u32>>> = Rc::default();
        let sink = changes.clone();
        let (field, cx) = cx.add_window_view(|window, cx| {
            NumberField::new(1..=10, 1, move |n, _| sink.borrow_mut().push(n), window, cx)
        });
        let kind = |cx: &mut VisualTestContext, text: &str| {
            let (input, text) = (
                field.read_with(cx, |field, _| field.input.clone()),
                text.to_owned(),
            );
            input.update_in(cx, |input, window, cx| {
                input.set_value("", window, cx);
                input.insert(text, window, cx);
            });
        };
        kind(cx, "7");
        kind(cx, "99");
        kind(cx, "x");
        assert_eq!(changes.borrow().as_slice(), [7, 10]);
    }
}
