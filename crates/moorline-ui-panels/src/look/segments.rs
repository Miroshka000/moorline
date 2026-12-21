use super::berth::Berth;
use super::controls::CONTROL_HEIGHT;
use super::ink::inked;
use super::plate::Plate;
use super::touch::Touch;
use gpui::{
    App, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, RenderOnce, Role,
    SharedString, StatefulInteractiveElement as _, Styled as _, Toggled, Window,
    prelude::FluentBuilder as _, px,
};
use gpui_component::{ActiveTheme as _, h_flex};
use std::rc::Rc;

/// Between the edge of the track and the plate in it.
const EDGE: Pixels = px(3.);
/// Air on both sides of a name.
const SIDE: Pixels = px(11.);

type OnTake<T> = Rc<dyn Fn(T, &mut Window, &mut App)>;

/// A few choices of which one is taken, all of them in sight and one click away. A plate lies
/// under the taken one and glides to the next.
#[derive(IntoElement)]
pub struct Segments<T: Copy + PartialEq + 'static> {
    id: &'static str,
    choices: Vec<(T, SharedString)>,
    taken: T,
    on_take: OnTake<T>,
}

/// The `choices` with their names; a click on another one than `taken` gives it to `on_take`.
/// Tests find each as `<id>-<index>`.
pub fn segments<T: Copy + PartialEq + 'static>(
    id: &'static str,
    choices: impl IntoIterator<Item = (T, String)>,
    taken: T,
    on_take: impl Fn(T, &mut Window, &mut App) + 'static,
) -> Segments<T> {
    let named = |(value, name): (T, String)| (value, SharedString::from(name));
    Segments {
        id,
        choices: choices.into_iter().map(named).collect(),
        taken,
        on_take: Rc::new(on_take),
    }
}

impl<T: Copy + PartialEq + 'static> RenderOnce for Segments<T> {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let radius = (theme.radius - px(1.5)).max(px(0.));
        let (ink, lit, id) = (theme.foreground, theme.list_hover, self.id);
        let berth = Berth::default();
        let plate = berth.glider("taken", plate_color(cx)).round(radius);
        let names: Vec<_> = (self.choices.iter().enumerate())
            .map(|(index, (value, name))| {
                let (value, taken) = (*value, *value == self.taken);
                let (on_take, touch) = (Rc::clone(&self.on_take), Touch::default());
                let warm = if taken { lit.opacity(0.) } else { lit };
                h_flex()
                    .id((id, index))
                    .debug_selector(move || format!("{id}-{index}"))
                    .role(Role::RadioButton)
                    .aria_label(name.clone())
                    .aria_toggled(Toggled::from(taken))
                    .relative()
                    .h_full()
                    .px(SIDE)
                    .cursor_pointer()
                    .tab_index(0)
                    .focus_visible(move |name| name.text_color(ink).underline())
                    .when(!taken, |segment| {
                        segment.on_click(move |_, window, cx| on_take(value, window, cx))
                    })
                    .child(Plate::new("plate", warm).round(radius).tells(&touch))
                    .when(taken, |segment| segment.child(berth.here(index as u64)))
                    .child(inked(&touch, "name", taken, name.clone(), cx))
            })
            .collect();
        h_flex()
            .id(id)
            .role(Role::RadioGroup)
            .relative()
            .flex_none()
            .h(CONTROL_HEIGHT)
            .p(EDGE)
            .rounded(theme.radius)
            .bg(theme.tab_bar_segmented)
            .text_sm()
            .whitespace_nowrap()
            .child(plate)
            .children(names)
    }
}

/// Lighter than the track in both themes.
fn plate_color(cx: &App) -> Hsla {
    let theme = cx.theme();
    if theme.is_dark() {
        theme.button_secondary_active
    } else {
        theme.background
    }
}
