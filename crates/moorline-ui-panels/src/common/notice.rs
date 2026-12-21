//! The one-line status a panel shows under its header: the last error or a short confirmation.

use super::format;
use gpui::{App, IntoElement, ParentElement, SharedString, Styled};
use gpui_component::{ActiveTheme, h_flex};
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

    /// One muted line, red for errors.
    pub fn render(&self, cx: &App) -> impl IntoElement + use<> {
        let color = match self.kind {
            NoticeKind::Info => cx.theme().muted_foreground,
            NoticeKind::Error => cx.theme().danger,
        };
        h_flex()
            .px_3()
            .py_1()
            .text_sm()
            .text_color(color)
            .child(self.text.clone())
    }
}

/// Renders the notice, if any.
pub fn render_notice(notice: &Option<Notice>, cx: &App) -> Option<impl IntoElement + use<>> {
    notice.as_ref().map(|notice| notice.render(cx))
}
