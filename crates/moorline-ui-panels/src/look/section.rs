//! The forms of the app: groups of fields, their titles in a column of their own.

use gpui::prelude::FluentBuilder;
use gpui::{AnyElement, App, Div, FontWeight, ParentElement, Pixels, Styled, div, px};
use gpui_component::{ActiveTheme, h_flex, v_flex};

/// From this width on the titles stand in a column of their own.
pub const ROOM_FOR_TITLES: Pixels = px(720.);
const TITLE_WIDTH: f32 = 176.;
/// The fields do not grow wider than this: long lines are hard to read.
const FIELDS_WIDTH: f32 = 540.;

/// A title and the fields under it, or next to it when there is room.
pub struct Section {
    title: String,
    fields: Div,
}

impl Section {
    /// An empty group called `title`.
    pub fn new(title: String) -> Self {
        Self {
            title,
            fields: v_flex().flex_1().min_w_0().max_w(px(FIELDS_WIDTH)).gap_3(),
        }
    }

    /// The group with its line above; `wide` puts the title to the left of the fields.
    pub fn lay_out(self, wide: bool, cx: &App) -> Div {
        let title = div().font_weight(FontWeight::MEDIUM).child(self.title);
        let frame = if wide {
            h_flex()
                .items_start()
                .child(title.flex_none().w(px(TITLE_WIDTH)))
        } else {
            v_flex().gap_3().child(title)
        };
        frame
            .w_full()
            .px_3()
            .py_5()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(self.fields)
    }
}

impl ParentElement for Section {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.fields.extend(elements);
    }
}

impl FluentBuilder for Section {}
