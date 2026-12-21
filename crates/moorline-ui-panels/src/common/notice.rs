//! The one-line status a panel shows under its header: the last error or a short confirmation.

use super::format;
use crate::look::{Unfold, unfold};
use gpui::{App, IntoElement, ParentElement, SharedString, Styled, div};
use gpui_component::ActiveTheme;
use moorline_api::KError;

/// Whether a notice reports an error or just informs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeKind {
    Info,
    Error,
}

/// What the panel last wants the user to know. Replaced by the next one, cleared on success.
#[derive(Debug, Clone, PartialEq)]
pub struct Notice {
    pub kind: NoticeKind,
    pub text: SharedString,
}

impl Notice {
    /// A neutral message, such as a confirmation.
    pub fn info(text: impl Into<SharedString>) -> Self {
        Self {
            kind: NoticeKind::Info,
            text: text.into(),
        }
    }

    /// The error in the interface language.
    pub fn error(error: &KError) -> Self {
        Self::error_text(format::error(error))
    }

    /// An error already put into words.
    pub fn error_text(text: impl Into<SharedString>) -> Self {
        Self {
            kind: NoticeKind::Error,
            text: text.into(),
        }
    }

    /// Muted text, red for errors; a long one takes the lines it needs.
    pub fn render(&self, cx: &App) -> impl IntoElement + use<> {
        let color = match self.kind {
            NoticeKind::Info => cx.theme().muted_foreground,
            NoticeKind::Error => cx.theme().danger,
        };
        div()
            .w_full()
            .flex_none()
            .px_3()
            .py_1p5()
            .text_sm()
            .text_color(color)
            .child(self.text.clone())
    }
}

/// The notice at the lower edge of a page, once there is something to say. Down there it moves
/// nothing: the row under the pointer stays where it is.
pub fn render_page_notice(notice: &Option<Notice>, cx: &App) -> Unfold {
    let line = |notice: &Notice| {
        div()
            .w_full()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(notice.render(cx))
    };
    unfold("page-notice", notice.as_ref().map(line))
}

/// The notice right under what it is about: a form, a field (`id` tells it from another one next
/// to it). Its place opens when there is something to say and closes when that is over.
pub fn render_notice(id: &'static str, notice: &Option<Notice>, cx: &App) -> Unfold {
    unfold(id, notice.as_ref().map(|notice| notice.render(cx)))
}
