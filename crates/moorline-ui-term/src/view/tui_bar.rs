//! The floating button bar over full-screen apps: each button sends its keys to the app;
//! secondary buttons wait behind a "more" menu.

use super::TerminalView;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, div,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::{ActiveTheme, IconName, Sizable, h_flex};
use moorline_api::KResult;
use moorline_api::term::{TuiButton, TuiProfile};
use rust_i18n::t;
use std::time::Duration;

/// Pause after a lone Escape: apps that read Esc as the start of a key sequence (busybox vi)
/// drop what follows it in the same burst. vim waits as long (`ttimeoutlen`).
const ESC_PAUSE: Duration = Duration::from_millis(100);
/// Debug selector of the "more" button (secondary buttons).
pub(super) const TUI_MORE_SELECTOR: &str = "terminal-tui-more";

impl TerminalView {
    /// Sends the keys of button `index` of the shown profile.
    pub fn press_tui_button(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(button) = self
            .tui
            .profile()
            .and_then(|profile| profile.buttons.get(index))
            .cloned()
        else {
            return;
        };
        match self.encode_words(&button) {
            Ok(words) => self.send_paced(words, cx),
            Err(error) => tracing::debug!(%error, label = %button.label, "TUI button keys invalid"),
        }
    }

    /// The button's keys word by word (the notation separates keys with spaces).
    fn encode_words(&self, button: &TuiButton) -> KResult<Vec<Vec<u8>>> {
        let model = self.model.lock();
        button
            .keys
            .split_whitespace()
            .map(|word| {
                let single = TuiButton {
                    keys: word.to_owned(),
                    ..button.clone()
                };
                self.core
                    .tui_profiles
                    .encode_button(model.as_ref(), &single)
            })
            .collect()
    }

    /// Sends `words` in order, pausing after each lone Escape.
    fn send_paced(&mut self, words: Vec<Vec<u8>>, cx: &mut Context<Self>) {
        let mut words = words.into_iter();
        for word in words.by_ref() {
            let lone_escape = word == b"\x1b";
            self.send_input(word, cx);
            if lone_escape {
                break;
            }
        }
        let rest: Vec<Vec<u8>> = words.collect();
        if rest.is_empty() {
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(ESC_PAUSE).await;
            if this
                .update(cx, |this, cx| this.send_paced(rest, cx))
                .is_err()
            {
                tracing::debug!("terminal closed while a TUI button was sending");
            }
        })
        .detach();
    }

    pub(super) fn render_tui_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let profile = self.tui.profile()?;
        if self.prompt.is_some() {
            return None;
        }
        let buttons = Self::tui_main_buttons(profile, cx);
        let more = self.tui_more_menu(profile, cx);
        let hide = Button::new("tui-hide")
            .icon(IconName::Close)
            .xsmall()
            .ghost()
            .tooltip(t!("tui.hide").to_string())
            .on_click(cx.listener(|this, _, _, cx| {
                this.tui.hide();
                cx.notify();
            }));
        let theme = cx.theme();
        Some(
            h_flex()
                .id("terminal-tui-bar")
                .absolute()
                .bottom_3()
                .right_4()
                .gap_1()
                .p_1()
                .bg(theme.popover)
                .border_1()
                .border_color(theme.border)
                .rounded(theme.radius)
                .children(buttons)
                .children(more)
                .child(hide)
                .into_any_element(),
        )
    }

    /// The profile's main buttons, in its order.
    fn tui_main_buttons(profile: &TuiProfile, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let main = profile
            .buttons
            .iter()
            .enumerate()
            .filter(|(_, b)| !b.secondary);
        main.map(|(index, button)| {
            Button::new(("tui-button", index))
                .label(button.label.clone())
                .xsmall()
                .outline()
                .on_click(cx.listener(move |this, _, _, cx| this.press_tui_button(index, cx)))
                .into_any_element()
        })
        .collect()
    }

    /// The profile's secondary buttons, behind one "more" button.
    fn tui_more_menu(&self, profile: &TuiProfile, cx: &mut Context<Self>) -> Option<AnyElement> {
        let secondary: Vec<(usize, SharedString)> = profile
            .buttons
            .iter()
            .enumerate()
            .filter(|(_, button)| button.secondary)
            .map(|(index, button)| (index, SharedString::from(button.label.clone())))
            .collect();
        if secondary.is_empty() {
            return None;
        }
        let view = cx.entity().downgrade();
        let more = Button::new("tui-more")
            .icon(IconName::Ellipsis)
            .xsmall()
            .ghost()
            .tooltip(t!("tui.more").to_string())
            .dropdown_menu(move |mut menu, _, _| {
                for (index, label) in &secondary {
                    let (index, view) = (*index, view.clone());
                    let item = PopupMenuItem::new(label.clone()).on_click(move |_, _, cx| {
                        let pressed = view.update(cx, |this, cx| this.press_tui_button(index, cx));
                        if pressed.is_err() {
                            tracing::debug!("terminal closed before its TUI menu button ran");
                        }
                    });
                    menu = menu.item(item);
                }
                menu
            });
        // The selector lets view tests find the button; it is a no-op in normal builds.
        Some(
            div()
                .debug_selector(|| TUI_MORE_SELECTOR.to_owned())
                .child(more)
                .into_any_element(),
        )
    }
}
