//! Tables of the pages: one line per item, its facts in columns under their titles.

use super::button::SoftButton;
use super::plate::Plate;
use super::touch::Touch;
use gpui::{
    AnyElement, App, Div, ElementId, InteractiveElement as _, ParentElement, SharedString,
    Stateful, Styled, div, px,
};
use gpui_component::{ActiveTheme as _, h_flex, v_flex};

/// Height of a row and of the titles above them.
const ROW_HEIGHT: f32 = 34.;
const TITLES_HEIGHT: f32 = 30.;
/// Room for one icon button at the end of a row.
const ACTION_WIDTH: f32 = 28.;

/// How wide a column is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Column {
    /// This many pixels.
    Fixed(f32),
    /// This many pixels, its content at the right end.
    End(f32),
    /// A share of the room the fixed columns leave.
    Share(f32),
}

impl Column {
    /// The last column of a table: `buttons` icon buttons fit into it.
    pub const fn actions(buttons: u8) -> Self {
        Self::Fixed(ACTION_WIDTH * buttons as f32)
    }
}

/// The cell of a column; longer content is cut with an ellipsis where it is text.
pub fn cell(column: Column) -> Div {
    let cell = div().min_w_0().truncate();
    match column {
        Column::Fixed(width) => cell.w(px(width)).flex_none(),
        Column::End(width) => cell.w(px(width)).flex_none().text_right(),
        Column::Share(share) => {
            let mut cell = cell.flex_1();
            cell.style().flex_grow = Some(share);
            cell
        }
    }
}

/// The line of column titles above the rows.
pub fn table_titles(columns: impl IntoIterator<Item = (Column, SharedString)>, cx: &App) -> Div {
    let theme = cx.theme();
    row_line()
        .min_h_0()
        .h(px(TITLES_HEIGHT))
        .flex_none()
        .border_b_1()
        .border_color(theme.border)
        .text_xs()
        .text_color(theme.muted_foreground)
        .children(
            columns
                .into_iter()
                .map(|(column, title)| cell(column).child(title)),
        )
}

/// A row: lit under the pointer, marked while `selected` (the keyboard's place in the list). Its
/// cells go into [`row_line`]; a question or an error may follow under them. `touch` hears of the
/// pointer, for [`row_end`].
pub fn table_row(
    id: impl Into<ElementId>,
    selected: bool,
    touch: &Touch,
    cx: &App,
) -> Stateful<Div> {
    let theme = cx.theme();
    let plate = Plate::new("plate", theme.list_hover).tells(touch);
    row_frame(id, cx).child(match selected {
        true => plate.rest(theme.list_active),
        false => plate,
    })
}

/// A row opened in its place in the list: a sheet with fields, not a line that is marked.
pub fn table_sheet(id: impl Into<ElementId>, cx: &App) -> Stateful<Div> {
    row_frame(id, cx).bg(cx.theme().secondary)
}

fn row_frame(id: impl Into<ElementId>, cx: &App) -> Stateful<Div> {
    v_flex()
        .id(id)
        .relative()
        .w_full()
        .flex_none()
        .border_b_1()
        .border_color(cx.theme().border)
}

/// The line a row's cells stand in.
pub fn row_line() -> Div {
    h_flex().w_full().min_h(px(ROW_HEIGHT)).gap_3().px_3()
}

/// A cell for what a computer reads or writes: addresses, ports, fingerprints, commands. A step
/// smaller than words: monospaced letters are larger at the same size.
pub fn mono_text(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .min_w_0()
        .truncate()
        .text_xs()
        .font_family(cx.theme().mono_font_family.clone())
        .child(text.into())
}

/// A quieter fact next to the one that matters.
pub fn quiet_text(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .min_w_0()
        .truncate()
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(text.into())
}

/// What a row says under its cells: a question, the reason of a failure.
pub fn row_note() -> Div {
    div().w_full().px_3().pb_2()
}

/// The last cell, for `buttons` icon buttons: as wide as [`Column::actions`].
pub fn end_cell(buttons: u8) -> Div {
    h_flex()
        .flex_none()
        .w(px(ACTION_WIDTH * f32::from(buttons)))
        .justify_end()
}

/// The end of a row: what it says at rest gives way to its buttons while the pointer is over the
/// row or the row is `selected`, so a list of twenty items does not say "delete" twenty times.
/// Tab stops only at the buttons of the selected row: a focused button is never out of sight.
pub fn row_end(
    touch: &Touch,
    selected: bool,
    resting: Option<AnyElement>,
    actions: Vec<SoftButton>,
) -> Div {
    let room = px(ACTION_WIDTH * actions.len() as f32);
    let resting = resting.map(|text| {
        touch.follow("resting", selected, |shown| {
            div().opacity(1. - shown).child(text)
        })
    });
    let buttons = h_flex()
        .absolute()
        .right_0()
        .children(actions.into_iter().map(|button| button.tab_stop(selected)));
    let buttons = touch.follow("buttons", selected, |shown| buttons.opacity(shown));
    h_flex()
        .relative()
        .flex_none()
        .min_w(room)
        .min_h(px(ROW_HEIGHT))
        .justify_end()
        .children(resting)
        .child(buttons)
}
