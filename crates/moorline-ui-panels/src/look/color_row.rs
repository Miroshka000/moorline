//! Choosing a color with one click, each shown as the line it will be.

use super::host_colors::HOST_COLORS;
use super::host_line::LINE_WIDTH;
use super::host_look::parse_color;
use super::motion::glide;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnimationExt as _, AnyElement, App, Div, Hsla, InteractiveElement as _, IntoElement,
    ParentElement, SharedString, StatefulInteractiveElement as _, Styled, Window, div, px,
};
use gpui_component::tooltip::Tooltip;
use gpui_component::{ActiveTheme, h_flex};
use std::rc::Rc;

/// A color to click, and the line in it: longer for the chosen one.
const SWATCH: f32 = 30.;
const LINE: f32 = 12.;
const CHOSEN_LINE: f32 = 20.;

type OnPick = Rc<dyn Fn(Option<String>, &mut Window, &mut App)>;

/// What stands for "no color of its own": its name and the color it comes out as, if any.
pub struct NoColor {
    pub name: String,
    pub color: Option<Hsla>,
}

/// `none`, the colors a host can have and, when `chosen` is another one, that color. The picked
/// `#rrggbb` (`None` for `none`) goes to `on_pick`. Tests find a color as `<id>-<rrggbb>`.
pub fn color_row(
    id: &'static str,
    none: NoColor,
    chosen: Option<&str>,
    on_pick: impl Fn(Option<String>, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let on_pick: OnPick = Rc::new(on_pick);
    let own = chosen
        .filter(|hex| HOST_COLORS.iter().all(|color| color.hex != *hex))
        .map(|hex| (Some(hex.to_owned()), hex.to_owned(), parse_color(hex)));
    let offered = HOST_COLORS.iter().map(|color| {
        (
            Some(color.hex.to_owned()),
            color.name(),
            parse_color(color.hex),
        )
    });
    let swatches: Vec<AnyElement> = [(None, none.name, none.color)]
        .into_iter()
        .chain(offered)
        .chain(own)
        .map(|(hex, name, color)| {
            let swatch = Swatch {
                id,
                chosen: hex.as_deref() == chosen,
                hex,
                name: name.into(),
                color,
            };
            swatch.render(on_pick.clone(), cx)
        })
        .collect();
    h_flex().flex_wrap().gap_0p5().children(swatches)
}

struct Swatch {
    id: &'static str,
    hex: Option<String>,
    name: SharedString,
    color: Option<Hsla>,
    chosen: bool,
}

impl Swatch {
    fn render(self, on_pick: OnPick, cx: &App) -> AnyElement {
        let theme = cx.theme();
        let (ink, edge, quiet) = (theme.foreground, theme.border, theme.muted_foreground);
        let key = self.hex.as_deref().unwrap_or("none");
        let id = SharedString::from(format!("{}-{}", self.id, key.trim_start_matches('#')));
        let selector = id.to_string();
        let (name, hex) = (self.name, self.hex);
        let frame = match self.chosen {
            true => ink,
            false => gpui::transparent_black(),
        };
        div()
            .id(id)
            .debug_selector(move || selector)
            .size(px(SWATCH))
            .flex()
            .items_center()
            .justify_center()
            .rounded(theme.radius)
            .border_1()
            .border_color(frame)
            .cursor_pointer()
            .tab_index(0)
            .when(!self.chosen, |swatch| {
                swatch
                    .hover(move |swatch| swatch.border_color(edge))
                    .focus_visible(move |swatch| swatch.border_color(quiet))
            })
            .tooltip(move |window, cx| Tooltip::new(name.clone()).build(window, cx))
            .on_click(move |_, window, cx| on_pick(hex.clone(), window, cx))
            .child(line(self.color, quiet, self.chosen))
            .into_any_element()
    }
}

/// The line in `color`; without one, the hollow line of something that has none.
fn line(color: Option<Hsla>, quiet: Hsla, chosen: bool) -> impl IntoElement {
    let height = if chosen { CHOSEN_LINE } else { LINE };
    div()
        .w(LINE_WIDTH * 2.)
        .rounded(LINE_WIDTH)
        .map(|line| match color {
            Some(color) => line.bg(color),
            None => line.border_1().border_color(quiet),
        })
        .with_spring("swatch-line", glide().to(height), |line, height| {
            line.h(px(height))
        })
}
