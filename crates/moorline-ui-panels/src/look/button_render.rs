//! Drawing a [`SoftButton`]: its plate, what is on it and how it feels.

use super::button::SoftButton;
use super::button_colors::ButtonColors;
use super::controls::CONTROL_HEIGHT;
use super::motion::fade;
use super::plate::Plate;
use super::touch::Touch;
use gpui::{
    AnimationExt as _, App, Div, FocusHandle, InteractiveElement as _, IntoElement,
    ParentElement as _, Rems, RenderOnce, Role, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Transformation, Window, div,
    prelude::FluentBuilder as _, px, rems,
};
use gpui_component::select::Caret;
use gpui_component::spinner::Spinner;
use gpui_component::tooltip::Tooltip;
use gpui_component::{ActiveTheme as _, Sizable as _, Size, StyledExt as _, h_flex};

/// Air on both sides of the words of a button.
const SIDE: Rems = Rems(0.75);
/// Side of a button that is only an icon, and of a smaller one that stands inside a line of text.
const ICON_SIDE: Rems = Rems(1.625);
const SMALL_ICON_SIDE: Rems = Rems(1.25);
/// How much of a button shows while it cannot be pressed.
const ASLEEP: f32 = 0.45;
/// The line around the button that has the keyboard.
const RING: f32 = 1.5;
/// How much an icon grows under the pointer.
const ICON_GROWS: f32 = 0.12;

impl SoftButton {
    /// The keyboard's place: the caller's, or one of its own.
    fn focus_handle(&self, window: &mut Window, cx: &mut App) -> FocusHandle {
        self.focus.clone().unwrap_or_else(|| {
            window
                .use_keyed_state(self.id.clone(), cx, |_, cx| cx.focus_handle())
                .read(cx)
                .clone()
        })
    }

    /// The plate under it, with a line around it while it has the keyboard.
    fn plate(&self, colors: &ButtonColors, has_keyboard: bool, touch: &Touch, cx: &App) -> Plate {
        let rest = if self.selected {
            colors.warm
        } else {
            colors.rest
        };
        let edge = match has_keyboard {
            true => Some((px(RING), colors.ring)),
            false => colors.edge.map(|edge| (px(1.), edge)),
        };
        Plate::new("plate", colors.warm)
            .tells(touch)
            .rest(rest)
            .pressed(colors.pressed)
            .round(cx.theme().radius)
            .asleep(!self.is_awake())
            .when_some(edge, |plate, (width, color)| plate.edge(width, color))
    }

    /// The words for who rests the pointer on it. Selected without a click of its own, it has its
    /// menu open: they would cover it.
    fn tip(&self) -> Option<SharedString> {
        let menu_is_open = self.selected && self.on_click.is_none();
        self.tooltip.clone().filter(|_| !menu_is_open)
    }

    /// It can be pressed now.
    fn is_awake(&self) -> bool {
        !self.disabled && !self.loading
    }

    fn content(&self, touch: &Touch) -> Div {
        let size = if self.small {
            Size::XSmall
        } else {
            Size::Small
        };
        let wheel = self.loading.then(|| Spinner::new().with_size(size));
        let icon = self.icon.clone().filter(|_| !self.loading);
        let icon = icon.map(|icon| {
            touch.follow("icon", self.selected, move |warm| {
                let grown = 1. + ICON_GROWS * warm;
                let grown = Transformation::scale(gpui::size(grown, grown));
                icon.with_size(size).transform(grown)
            })
        });
        h_flex()
            .relative()
            .min_w_0()
            .gap_1p5()
            .whitespace_nowrap()
            .children(wheel)
            .children(icon)
            .children(self.label.clone())
            .when(self.caret, |content| content.child(Caret::new(size)))
    }

    /// Its size: a button without words is a square.
    fn frame(&self, base: Stateful<Div>) -> Stateful<Div> {
        let side = if self.small {
            SMALL_ICON_SIDE
        } else {
            ICON_SIDE
        };
        match (&self.label, self.small) {
            (None, _) => base.size(side),
            (Some(_), true) => base.h(side).px(rems(0.375)).text_xs(),
            (Some(_), false) => base.h(CONTROL_HEIGHT).px(SIDE).text_sm(),
        }
    }
}

impl RenderOnce for SoftButton {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus = self.focus_handle(window, cx);
        let has_keyboard = focus.is_focused(window) && window.last_input_was_keyboard();
        let colors = ButtonColors::of(self.variant, self.outline, cx);
        let (touch, awake) = (Touch::default(), self.is_awake());
        let plate = self.plate(&colors, has_keyboard, &touch, cx);
        let content = self.content(&touch);
        // The caller's own style comes last.
        let own_style = std::mem::take(self.base.style());
        let shown = if self.disabled { ASLEEP } else { 1. };
        let own_opacity = own_style.opacity.unwrap_or(1.);
        let base = std::mem::replace(&mut self.base, div().id("taken"));
        let name = self.label.clone().or_else(|| self.tooltip.clone());
        let tip = self.tip();
        self.frame(base)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .rounded(cx.theme().radius)
            .text_color(colors.ink)
            .role(Role::Button)
            .when_some(name, |button, name| button.aria_label(name))
            .track_focus(&focus.tab_stop(self.tab_stop && !self.disabled))
            // Pressing a button takes the keyboard from nobody.
            .on_any_mouse_down(|_, window, _| window.prevent_default())
            .when(awake, |button| button.cursor_pointer())
            .when_some(self.on_click.filter(|_| awake), |button, on_click| {
                button.on_click(move |event, window, cx| on_click(event, window, cx))
            })
            .when_some(tip, |button, tip| {
                button.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            })
            .refine_style(&own_style)
            .child(plate)
            .child(content)
            .with_spring("awake", fade().to(shown), move |button, shown: f32| {
                button.opacity(shown * own_opacity)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::IconName;
    use gpui_component::Selectable as _;

    #[test]
    fn a_tooltip_never_covers_the_menu_of_its_button() {
        let button = || SoftButton::icon_only("add", IconName::Plus, "Add");
        assert_eq!(button().tip().as_deref(), Some("Add"));
        assert_eq!(button().selected(true).tip(), None, "its menu is open");
        let switch = button().on_click(|_, _, _| ()).selected(true);
        assert_eq!(switch.tip().as_deref(), Some("Add"), "it is only on");
    }
}
