//! Buttons, fields and lists to choose from: one height and one softness, so any of them can stand
//! next to any other.

use super::button::SoftButton;
use gpui::{App, ElementId, Entity, Rems, SharedString, Styled as _};
use gpui_component::input::{Input, InputState};
use gpui_component::searchable_list::{SearchableListDelegate, SearchableListItem};
use gpui_component::select::{Select, SelectState};
use gpui_component::{ActiveTheme as _, Icon, Sizable as _};

/// Height of a control: 28 px at the usual density.
pub const CONTROL_HEIGHT: Rems = Rems(1.75);

/// A button with words on it, a quiet one until it is made `primary()`, `danger()` or `ghost()`.
pub fn text_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> SoftButton {
    SoftButton::text(id, label)
}

/// A quiet button that is only an icon; `name` is its tooltip and what a screen reader says.
pub fn icon_button(
    id: impl Into<ElementId>,
    icon: impl Into<Icon>,
    name: impl Into<SharedString>,
) -> SoftButton {
    SoftButton::icon_only(id, icon, name)
}

/// A field of one line.
pub fn text_field(state: &Entity<InputState>) -> Input {
    Input::new(state).small().min_h(CONTROL_HEIGHT)
}

/// A field for what a computer reads: addresses, ports, paths, commands.
pub fn code_field(state: &Entity<InputState>, cx: &App) -> Input {
    text_field(state).font_family(cx.theme().mono_font_family.clone())
}

/// A list to choose one item from.
pub fn select_field<D>(state: &Entity<SelectState<D>>) -> Select<D>
where
    D: SearchableListDelegate + 'static,
    <D::Item as SearchableListItem>::Value: PartialEq + Clone,
{
    Select::new(state).small().h(CONTROL_HEIGHT)
}
