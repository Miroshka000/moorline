//! How the tabs share the strip. While they fit they are as wide as their titles, with room for
//! "×". Then they give up that room, all but the open one. Then the widest titles are cut, as in a
//! browser, but not below the least: the strip scrolls.

use super::TabInfo;
use gpui::{App, Pixels, Rems, SharedString, TextRun, Window, font, px};
use gpui_component::ActiveTheme as _;
use moorline_ui_panels::look::LINE_WIDTH;
use std::ops::Range;

/// Widest a tab grows without "×"; longer titles are cut.
const MOST: Pixels = px(216.);
/// The least it shrinks to: the names of the sections fit, but for the longest.
const LEAST: Pixels = px(94.);
/// Air before what is on a tab, and between its line and its title.
pub(super) const TAB_START: Rems = Rems(0.75);
pub(super) const TAB_GAP: Rems = Rems(0.625);
/// What follows the title: air, or "×" with air on both sides.
const TAB_END: Rems = Rems(0.625);
const CLOSE_ROOM: Rems = Rems(2.125);
/// Size of the title: `text_sm`.
const TITLE_SIZE: Rems = Rems(0.875);
/// This much of a tab may be out of sight before it counts as hidden.
const SLACK: Pixels = px(2.);

/// The width of a tab, and what of it is left after the title.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct TabWidth {
    pub all: Pixels,
    pub after_title: Pixels,
    /// The title does not fit.
    pub is_cut: bool,
}

/// How wide the tabs are when all of them share `room`. The one at `open` always shows its "×".
pub(super) fn tab_widths(
    tabs: &[TabInfo],
    open: Option<usize>,
    room: Pixels,
    window: &Window,
    cx: &App,
) -> Vec<TabWidth> {
    let rem = window.rem_size();
    let (end, close_room) = (TAB_END.to_pixels(rem), CLOSE_ROOM.to_pixels(rem));
    let tight: Vec<Pixels> = tabs.iter().map(|tab| tight(tab, window, cx)).collect();
    let (shared, spare) = share(&tight, open.is_some(), room, close_room - end);
    let shares = shared.iter().zip(&tight).enumerate();
    shares
        .map(|(index, (width, tight))| {
            let after_title = match Some(index) == open {
                true => close_room,
                false => end + spare,
            };
            TabWidth {
                all: *width - end + after_title,
                after_title,
                is_cut: width < tight,
            }
        })
        .collect()
}

/// How wide the tab of `info` is without room for "×".
fn tight(info: &TabInfo, window: &Window, cx: &App) -> Pixels {
    let rem = window.rem_size();
    let line = info
        .line
        .map_or(px(0.), |_| LINE_WIDTH + TAB_GAP.to_pixels(rem));
    let around = (TAB_START.to_pixels(rem) + TAB_END.to_pixels(rem)) + line;
    let title = title_length(&info.title, window, cx);
    (around + title).ceil().min(MOST)
}

/// How long a title is as it is written on a tab, and a pixel, so it is never cut for a rounding.
fn title_length(title: &str, window: &Window, cx: &App) -> Pixels {
    let line = SharedString::from(title.lines().next().unwrap_or_default().to_owned());
    let run = TextRun {
        len: line.len(),
        font: font(cx.theme().font_family.clone()),
        color: cx.theme().foreground,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let size = TITLE_SIZE.to_pixels(window.rem_size());
    let shaped = window.text_system().shape_line(line, size, &[run], None);
    shaped.width() + px(1.)
}

/// `tight` widths cut to fit `room`, and what is left for each tab's "×", of the `close` it takes.
/// The open tab takes all of that.
fn share(tight: &[Pixels], is_open: bool, room: Pixels, close: Pixels) -> (Vec<Pixels>, Pixels) {
    let room = if is_open { room - close } else { room };
    let taken = total(tight.iter().copied());
    let others = tight.len() - usize::from(is_open);
    if taken <= room {
        let spare = (room - taken) / others.max(1) as f32;
        return (tight.to_vec(), spare.floor().min(close));
    }
    let mut by_width = tight.to_vec();
    by_width.sort();
    let (mut left, mut most) = (room, MOST);
    for (index, width) in by_width.iter().enumerate() {
        let fair = left / (by_width.len() - index) as f32;
        if *width > fair {
            most = fair.floor().max(LEAST);
            break;
        }
        left -= *width;
    }
    let cut = tight.iter().map(|width| (*width).min(most)).collect();
    (cut, px(0.))
}

/// The sum of `widths`.
pub(super) fn total(widths: impl Iterator<Item = Pixels>) -> Pixels {
    widths.fold(px(0.), |sum, width| sum + width)
}

/// How many tabs cannot be seen whole while the strip shows the stretch `seen`.
pub(super) fn hidden_tabs(widths: &[TabWidth], seen: Range<Pixels>) -> usize {
    let mut start = px(0.);
    let mut is_hidden = |width: &TabWidth| {
        let end = start + width.all;
        let hidden = start < seen.start - SLACK || end > seen.end + SLACK;
        start = end;
        hidden
    };
    widths.iter().filter(|width| is_hidden(width)).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLOSE: f32 = 24.;

    /// The widths without "×", and what is left for it on every tab but the open one.
    fn shared(tight: &[f32], room: f32) -> (Vec<f32>, f32) {
        let tight: Vec<Pixels> = tight.iter().copied().map(px).collect();
        let (widths, spare) = share(&tight, !tight.is_empty(), px(room), px(CLOSE));
        let widths = widths.into_iter().map(f32::from).collect();
        (widths, spare.into())
    }

    #[test]
    fn tabs_that_fit_have_room_for_everything() {
        let tabs = [100., 200., 80.];
        assert_eq!(shared(&tabs, 460.), (tabs.to_vec(), CLOSE));
        assert_eq!(shared(&[], 460.), (vec![], CLOSE));
    }

    #[test]
    fn the_room_of_the_crosses_goes_before_the_titles() {
        let tabs = [100., 200., 80.];
        let (widths, spare) = shared(&tabs, 420.);
        assert_eq!(widths, tabs, "every title is whole");
        assert_eq!(spare, 8., "16 pixels for the two that are not open");
    }

    #[test]
    fn the_widest_titles_are_cut_first() {
        assert_eq!(
            shared(&[100., 200., 80.], 364.),
            (vec![100., 160., 80.], 0.)
        );
        assert_eq!(
            shared(&[200., 200., 80.], 364.),
            (vec![130., 130., 80.], 0.)
        );
    }

    #[test]
    fn no_tab_gets_too_narrow_to_be_read() {
        let least = f32::from(LEAST);
        let (widths, _) = shared(&[200., 80., 200., 200.], 100.);
        assert_eq!(widths, [least, 80., least, least]);
    }

    #[test]
    fn tabs_out_of_sight_are_counted() {
        let width = TabWidth {
            all: px(100.),
            after_title: px(10.),
            is_cut: false,
        };
        let hidden = |from: f32, to: f32| hidden_tabs(&[width; 5], px(from)..px(to));
        assert_eq!(hidden(0., 500.), 0);
        assert_eq!(hidden(0., 250.), 3, "a cut one is hidden too");
        assert_eq!(hidden(100., 400.), 2);
        assert_eq!(hidden(101., 399.), 2, "a pixel does not count");
    }
}
