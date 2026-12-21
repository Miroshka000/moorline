//! The search bar over the top right corner: the query, how many matches, case and regex
//! toggles, older/newer and close. Escape closes it.

use super::TerminalView;
use crate::search::SearchResults;
use gpui::{
    AnyElement, App, ClickEvent, Context, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Styled, Window, div, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::Input;
use gpui_component::{ActiveTheme, IconName, Selectable, Sizable, h_flex};
use rust_i18n::t;

/// Width of the bar.
const BAR_WIDTH: f32 = 380.;

/// "3 of 17", "No matches", or nothing before the first query.
fn match_count(results: &SearchResults, query: &str) -> String {
    match (results.position(), results.len()) {
        (_, 0) if query.is_empty() => String::new(),
        (_, 0) => t!("search.none").to_string(),
        (Some(position), total) => {
            t!("search.count", current = position, total = total).to_string()
        }
        (None, total) => total.to_string(),
    }
}

/// A small quiet button of the bar; its face is an icon or, for the switches, two letters.
fn bar_button(
    id: &'static str,
    tooltip: impl ToString,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Button {
    Button::new(id)
        .xsmall()
        .ghost()
        .tooltip(tooltip.to_string())
        .on_click(on_click)
}

impl TerminalView {
    pub(super) fn render_search(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let search = self.search.as_ref()?;
        let theme = cx.theme();
        let count = div()
            .flex_none()
            .text_xs()
            .text_color(theme.muted_foreground)
            .child(match_count(&search.results, search.results_text()));
        let older = cx.listener(|this, _, _, cx| this.step_search(true, cx));
        let newer = cx.listener(|this, _, _, cx| this.step_search(false, cx));
        let close = cx.listener(|this, _, window, cx| this.close_search(window, cx));
        Some(
            h_flex()
                .id("terminal-search")
                .absolute()
                .top_2()
                .right_4()
                .w(px(BAR_WIDTH))
                .gap_1()
                .p_1()
                .bg(theme.popover)
                .border_1()
                .border_color(theme.border)
                .rounded(theme.radius)
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        this.close_search(window, cx);
                    }
                }))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(Input::new(&search.input).small()),
                )
                .child(count)
                .children(self.search_toggles(cx))
                .child(
                    bar_button("search-older", t!("search.older"), older).icon(IconName::ChevronUp),
                )
                .child(
                    bar_button("search-newer", t!("search.newer"), newer)
                        .icon(IconName::ChevronDown),
                )
                .child(bar_button("search-close", t!("common.close"), close).icon(IconName::Close))
                .into_any_element(),
        )
    }

    /// Case and regex switches.
    fn search_toggles(&self, cx: &mut Context<Self>) -> Vec<Button> {
        let Some(search) = self.search.as_ref() else {
            return Vec::new();
        };
        let case = cx.listener(|this, _, _, cx| this.toggle_search_option(false, cx));
        let regex = cx.listener(|this, _, _, cx| this.toggle_search_option(true, cx));
        vec![
            bar_button("search-case", t!("search.case"), case)
                .label("Aa")
                .selected(search.case_sensitive),
            bar_button("search-regex", t!("search.regex"), regex)
                .label(".*")
                .selected(search.regex),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::{AbsMatch, Viewport};

    #[test]
    fn the_count_reads_position_of_total() {
        assert_eq!(match_count(&SearchResults::default(), ""), "");
        assert_eq!(match_count(&SearchResults::default(), "x"), "No matches");
        let found = AbsMatch {
            start: (0, 0),
            end: (0, 1),
        };
        let viewport = Viewport {
            scrollback_len: 0,
            scroll_offset: 0,
            rows: 5,
        };
        let results = SearchResults::new(vec![found, found], viewport);
        assert_eq!(match_count(&results, "x"), "2 of 2");
    }
}
