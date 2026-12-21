use super::berth::Berth;
use super::ink::inked;
use super::plate::Plate;
use super::touch::Touch;
use gpui::{
    App, Div, Edges, ElementId, InteractiveElement as _, ParentElement as _, Pixels, SharedString,
    Stateful, Styled as _, prelude::FluentBuilder as _, px,
};
use gpui_component::{ActiveTheme as _, h_flex};

/// Air on both sides of a name, and how high the line under the shown one is.
const SIDE: Pixels = px(10.);
const LINE: Pixels = px(2.);
/// Air between the plate under the pointer and the edges of the bar.
const PLATE_AIR: Pixels = px(5.);

/// Names of which a single one is shown (the panels of a host, the pages of the settings): that
/// one in ink with a line under it, the others quiet. The line glides to the next one.
pub struct SwitchNames {
    berth: Berth,
    names: Div,
}

impl SwitchNames {
    /// As high as the bar they stand in.
    pub fn new(cx: &App) -> Self {
        let berth = Berth::default();
        let line = berth
            .glider("shown", cx.theme().link)
            .underline(LINE)
            .round(LINE / 2.)
            .inset(Edges {
                left: SIDE,
                right: SIDE,
                ..Edges::default()
            });
        let names = h_flex().relative().h_full().flex_none().child(line);
        Self { berth, names }
    }

    /// The next name. Tab reaches it, Enter and Space press it; `finish` says what it does.
    pub fn name(
        mut self,
        id: impl Into<ElementId>,
        name: impl Into<SharedString>,
        shown: bool,
        cx: &App,
        finish: impl FnOnce(Stateful<Div>) -> Stateful<Div>,
    ) -> Self {
        let (theme, touch) = (cx.theme(), Touch::default());
        let ring = theme.ring;
        let id = id.into();
        let plate = Plate::new("plate", theme.list_hover)
            .round(theme.radius)
            .inset(Edges {
                top: PLATE_AIR,
                bottom: PLATE_AIR,
                ..Edges::default()
            })
            .tells(&touch);
        let button = h_flex()
            .id(id.clone())
            .relative()
            .h_full()
            .flex_none()
            .px(SIDE)
            .cursor_pointer()
            .tab_index(0)
            .text_sm()
            .focus_visible(move |name| name.text_color(ring).underline())
            .child(plate)
            .when(shown, |name| name.child(self.berth.here(key_of(&id))))
            .child(inked(&touch, "name", shown, name, cx));
        self.names = self.names.child(finish(button));
        self
    }

    /// All of them side by side.
    pub fn finish(self) -> Div {
        self.names
    }
}

/// A number that tells one name from another.
fn key_of(id: &ElementId) -> u64 {
    use std::hash::{DefaultHasher, Hash as _, Hasher as _};
    let mut hasher = DefaultHasher::new();
    id.hash(&mut hasher);
    hasher.finish()
}
