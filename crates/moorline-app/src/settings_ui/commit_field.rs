use gpui::{
    App, AppContext as _, Context, Entity, Focusable as _, IntoElement, Render, SharedString,
    Subscription, Window,
};
use gpui_component::Sizable as _;
use gpui_component::input::{Input, InputEvent, InputState};
use std::rc::Rc;

type OnCommit = Rc<dyn Fn(&str, &mut Window, &mut App)>;

/// A text field that applies its value on Enter or when it loses focus, not on every keystroke:
/// a half-typed color or font name is never applied.
pub struct CommitField {
    input: Entity<InputState>,
    on_commit: OnCommit,
    _subscription: Subscription,
}

impl CommitField {
    pub fn new(
        placeholder: String,
        on_commit: impl Fn(&str, &mut Window, &mut App) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let subscription = cx.subscribe_in(&input, window, Self::on_input);
        Self {
            input,
            on_commit: Rc::new(on_commit),
            _subscription: subscription,
        }
    }

    /// Shows `value` unless the user is typing in the field.
    pub fn show(&self, value: &str, window: &mut Window, cx: &mut Context<Self>) {
        let state = self.input.read(cx);
        if state.focus_handle(cx).is_focused(window) || state.value().as_ref() == value {
            return;
        }
        let value = SharedString::from(value.to_owned());
        self.input
            .update(cx, |input, cx| input.set_value(value, window, cx));
    }

    /// Empties the field (after an "add" went through).
    pub fn clear(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.input
            .update(cx, |input, cx| input.set_value("", window, cx));
    }

    pub fn value(&self, cx: &App) -> String {
        self.input.read(cx).value().to_string()
    }

    fn on_input(
        &mut self,
        input: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
            let value = input.read(cx).value().to_string();
            (self.on_commit)(&value, window, cx);
        }
    }
}

impl Render for CommitField {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Input::new(&self.input).small()
    }
}
