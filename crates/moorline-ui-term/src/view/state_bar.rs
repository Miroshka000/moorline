//! What the view says about its shell: a short label while the connection is being restored, a
//! bar under the terminal when the shell ended or could not start.

use super::text_button::text_button;
use super::{ShellState, TerminalSource, TerminalView};
use crate::display_text::escape_for_display;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Styled, div,
    px,
};
use gpui_component::button::ButtonVariants;
use gpui_component::{ActiveTheme, h_flex};
use rust_i18n::t;

/// Characters of a start error shown after its headline.
const ERROR_CHARS: usize = 300;
/// Height of the bar while its text fits one line.
const BAR_HEIGHT: f32 = 44.;

/// The bar of a shell that is gone.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Ended {
    message: String,
    /// Why, when it is known.
    detail: String,
    /// What the button that starts the shell again says.
    action: String,
}

fn ended(state: &ShellState, local: bool) -> Option<Ended> {
    match state {
        ShellState::Running | ShellState::Starting | ShellState::Reconnecting => None,
        ShellState::Exited { code } => Some(Ended {
            message: match code {
                Some(code) => t!("state.exited_code", code = code).into_owned(),
                None => t!("state.exited").into_owned(),
            },
            detail: String::new(),
            action: t!("state.reopen").into_owned(),
        }),
        ShellState::Failed { message } => Some(Ended {
            message: if local {
                t!("state.failed_local").into_owned()
            } else {
                t!("state.failed_host").into_owned()
            },
            detail: escape_for_display(message, ERROR_CHARS),
            action: t!("state.retry").into_owned(),
        }),
    }
}

impl TerminalView {
    /// Over the corner of the grid while the connection is being restored. A shell that starts
    /// needs none: the app draws the state on the line along the terminal and in the bar above.
    pub(super) fn render_state_label(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.state != ShellState::Reconnecting {
            return None;
        }
        let theme = cx.theme();
        let label = div()
            .absolute()
            .top_2()
            .right_4()
            .px_2()
            .py_1()
            .text_xs()
            .bg(theme.popover)
            .text_color(theme.muted_foreground)
            .border_1()
            .border_color(theme.border)
            .rounded(theme.radius)
            .child(t!("state.reconnecting").into_owned());
        Some(label.into_any_element())
    }

    /// Under the grid, which gives up a line or two: what the shell printed last stays in sight.
    pub(super) fn render_ended(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let local = matches!(self.source, TerminalSource::Local { .. });
        let Ended {
            message,
            detail,
            action,
        } = ended(&self.state, local)?;
        let theme = cx.theme();
        let (quiet, border) = (theme.muted_foreground, theme.border);
        let reopen = text_button("terminal-reopen", action)
            .primary()
            .on_click(cx.listener(|this, _, window, cx| this.reopen(window, cx)));
        let words = h_flex()
            .flex_1()
            .min_w_0()
            .flex_wrap()
            .gap_x_3()
            .child(div().font_weight(FontWeight::MEDIUM).child(message))
            .child(div().min_w_0().text_color(quiet).child(detail));
        Some(
            h_flex()
                .id("terminal-state")
                .flex_none()
                .w_full()
                .min_h(px(BAR_HEIGHT))
                .gap_3()
                .px_3()
                .py_1p5()
                .text_sm()
                .border_t_1()
                .border_color(border)
                .child(words)
                .child(
                    div()
                        .flex_none()
                        .text_xs()
                        .text_color(quiet)
                        .child(t!("state.reopen_hint").into_owned()),
                )
                .child(reopen)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_shell_that_is_gone_has_a_bar_and_errors_are_escaped() {
        for state in [
            ShellState::Running,
            ShellState::Starting,
            ShellState::Reconnecting,
        ] {
            assert_eq!(ended(&state, true), None);
        }
        let failed = ShellState::Failed {
            message: "refused\u{202e}".to_owned(),
        };
        let bar = ended(&failed, false).expect("a failed start offers a retry");
        assert_eq!(bar.detail, "refused\\u{202e}");
    }
}
