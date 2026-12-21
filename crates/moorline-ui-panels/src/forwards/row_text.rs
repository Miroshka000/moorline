//! What a forward's row says in words.

use super::rows::ForwardRow;
use super::view::ForwardsPanel;
use crate::look::row_note;
use gpui::{Context, Div, FontWeight, Hsla, ParentElement, Styled, div};
use gpui_component::ActiveTheme;
use moorline_api::forward::ForwardState;
use rust_i18n::t;

/// Its name, or that it has none.
pub(super) fn name(row: &ForwardRow, cx: &Context<ForwardsPanel>) -> Div {
    match &row.spec.label {
        Some(label) => div().font_weight(FontWeight::MEDIUM).child(label.clone()),
        None => div()
            .text_color(cx.theme().muted_foreground)
            .child(t!("forwards.unnamed").into_owned()),
    }
}

/// The state as one short word in its color: running green, failed red, the rest muted.
pub(super) fn state_word(row: &ForwardRow, cx: &Context<ForwardsPanel>) -> Div {
    let theme = cx.theme();
    let (text, color): (_, Hsla) = match row.live.as_ref().map(|live| &live.state) {
        Some(ForwardState::Listening { .. }) => (t!("forwards.listening"), theme.success),
        Some(ForwardState::Starting) => (t!("forwards.starting"), theme.muted_foreground),
        Some(ForwardState::Failed { .. }) => (t!("forwards.failed"), theme.danger),
        Some(ForwardState::Stopped) | None => (t!("forwards.stopped"), theme.muted_foreground),
    };
    div()
        .flex_none()
        .text_sm()
        .text_color(color)
        .child(text.into_owned())
}

/// Why a forward does not run, in full.
pub(super) fn failure(row: &ForwardRow, cx: &Context<ForwardsPanel>) -> Option<Div> {
    let Some(ForwardState::Failed { error }) = row.live.as_ref().map(|live| &live.state) else {
        return None;
    };
    let reason = div()
        .text_sm()
        .text_color(cx.theme().danger)
        .child(error.clone());
    Some(row_note().child(reason))
}
