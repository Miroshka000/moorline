use gpui::{
    App, Div, Edges, InteractiveElement as _, Pixels, SharedString, Stateful, Styled as _,
    prelude::*, px,
};
use gpui_component::{ActiveTheme as _, h_flex};
use moorline_ui_panels::look::{Berth, Plate, Touch};
use std::hash::{DefaultHasher, Hash as _, Hasher as _};

/// Air between the plates of the column and its edges.
pub(super) const PLATE_INSET: Edges<Pixels> = Edges {
    top: px(0.),
    right: px(5.),
    bottom: px(0.),
    left: px(5.),
};

/// A row of the column: a plate warms up under the pointer, and the column's own plate lies
/// under the row that is `here`, the open page or the host of the open terminal. It takes the
/// keyboard with Tab; Enter clicks it.
pub(super) fn column_row(
    id: SharedString,
    here: Option<&Berth>,
    touch: &Touch,
    cx: &App,
) -> Stateful<Div> {
    let theme = cx.theme();
    let ring = theme.ring;
    let place = here.map(|berth| berth.here(key_of(&id)));
    // The row that is here has the plate of the column under it: a second one would dull it.
    let warm = match here {
        Some(_) => theme.list_hover.opacity(0.),
        None => theme.list_hover,
    };
    let plate = Plate::new("plate", warm)
        .round(theme.radius)
        .inset(PLATE_INSET)
        .tells(touch);
    h_flex()
        .id(id)
        .relative()
        .flex_none()
        .tab_index(0)
        .cursor_pointer()
        .border_1()
        .border_color(gpui::transparent_black())
        .rounded(theme.radius)
        .focus_visible(move |row| row.border_color(ring))
        .child(plate)
        .children(place)
}

/// A number that tells one row from another.
fn key_of(id: &SharedString) -> u64 {
    let mut hasher = DefaultHasher::new();
    id.hash(&mut hasher);
    hasher.finish()
}
