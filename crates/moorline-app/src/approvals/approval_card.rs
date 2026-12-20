use super::{ApprovalFeed, DisplayPiece, display_lines, escape_hidden};
use crate::agent_modes::mode_label;
use chrono::Utc;
use gpui::{
    AnyElement, App, ElementId, FocusHandle, HighlightStyle, InteractiveElement, IntoElement,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, StyledText, WeakEntity, div,
    prelude::FluentBuilder as _, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use moorline_api::agent::{ApprovalDecision, ApprovalRequest, AskReason, ToolClass};
use rust_i18n::t;
use std::ops::Range;

/// Tallest the command box grows before it scrolls; the command is never cut.
const DETAIL_MAX_HEIGHT: f32 = 180.;
/// What "for 10 minutes" grants.
pub const GRANT_MINUTES: u32 = 10;

/// One waiting request: header, summary, the exact command, why it asks, and the answers.
pub fn approval_card(
    request: &ApprovalRequest,
    index: usize,
    first_button: Option<FocusHandle>,
    feed: WeakEntity<ApprovalFeed>,
    cx: &App,
) -> AnyElement {
    let theme = cx.theme();
    v_flex()
        .gap_2()
        .px_3()
        .py_2()
        .border_b_1()
        .border_color(theme.border)
        .bg(theme.background)
        .child(header(request, cx))
        .child(div().text_sm().child(escape_hidden(&request.summary)))
        .child(detail_box(&request.detail, index, cx))
        .when(!request.local_paths.is_empty(), |card| {
            card.child(local_paths(request, cx))
        })
        .when(!request.reasons.is_empty(), |card| {
            card.child(reasons(&request.reasons, cx))
        })
        .child(buttons(request, index, first_button, feed))
        .into_any_element()
}

fn header(request: &ApprovalRequest, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let hosts = request
        .hosts
        .iter()
        .map(|host| format!("{} · {}", escape_hidden(&host.label), mode_label(host.mode)))
        .collect::<Vec<_>>()
        .join(", ");
    let class_color = if request.class == ToolClass::Dangerous {
        theme.danger
    } else {
        theme.muted_foreground
    };
    let left = (request.expires_at - Utc::now()).num_seconds().max(0);
    h_flex()
        .gap_3()
        .text_xs()
        .child(
            div()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(escape_hidden(&request.client)),
        )
        .child(div().child(request.tool.as_str()))
        .child(
            div()
                .text_color(class_color)
                .child(class_label(request.class)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_color(theme.muted_foreground)
                .child(hosts),
        )
        .child(
            div()
                .text_color(theme.muted_foreground)
                .child(t!("approvals.expires_in", seconds = left).into_owned()),
        )
}

/// The command or path exactly as it will run: escapes stand out in the warning color, each
/// escaped newline ends a line, long lines wrap, a tall command scrolls.
fn detail_box(detail: &str, index: usize, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let escape_style = HighlightStyle {
        color: Some(theme.warning),
        background_color: Some(theme.muted),
        ..HighlightStyle::default()
    };
    let lines = display_lines(detail).into_iter().map(|pieces| {
        let (text, highlights) = styled_line(&pieces, escape_style);
        div()
            .min_h(px(1.))
            .child(StyledText::new(text).with_highlights(highlights))
    });
    v_flex()
        .id(ElementId::NamedInteger(
            "approval-detail".into(),
            index as u64,
        ))
        .max_h(px(DETAIL_MAX_HEIGHT))
        .overflow_y_scroll()
        .p_2()
        .rounded(theme.radius)
        .bg(theme.secondary)
        .font_family(theme.mono_font_family.clone())
        .text_size(theme.mono_font_size)
        .children(lines)
}

/// One display line as text plus the ranges of its escapes.
pub fn styled_line(
    pieces: &[DisplayPiece],
    escape: HighlightStyle,
) -> (SharedString, Vec<(Range<usize>, HighlightStyle)>) {
    let mut text = String::new();
    let mut highlights = Vec::new();
    for piece in pieces {
        match piece {
            DisplayPiece::Text(plain) => text.push_str(plain),
            DisplayPiece::Escape(escaped) => {
                let start = text.len();
                text.push_str(escaped);
                highlights.push((start..text.len(), escape));
            }
        }
    }
    (SharedString::from(text), highlights)
}

fn local_paths(request: &ApprovalRequest, cx: &App) -> impl IntoElement {
    v_flex()
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(t!("approvals.local_files").into_owned())
        .children(
            request
                .local_paths
                .iter()
                .map(|path| div().pl_2().child(escape_hidden(path))),
        )
}

fn reasons(reasons: &[AskReason], cx: &App) -> impl IntoElement {
    v_flex()
        .text_xs()
        .child(
            div()
                .text_color(cx.theme().muted_foreground)
                .child(t!("approvals.why").into_owned()),
        )
        .children(
            reasons
                .iter()
                .map(|reason| div().pl_2().child(reason_text(reason))),
        )
}

pub fn reason_text(reason: &AskReason) -> String {
    match reason {
        AskReason::Dangerous => t!("approvals.reason_dangerous"),
        AskReason::Rule(rule) => t!("approvals.reason_rule", rule = escape_hidden(rule)),
        AskReason::SensitivePath(path) => {
            t!("approvals.reason_sensitive", path = escape_hidden(path))
        }
        AskReason::CodePath(path) => t!("approvals.reason_code_path", path = escape_hidden(path)),
    }
    .into_owned()
}

pub fn class_label(class: ToolClass) -> String {
    match class {
        ToolClass::Read => t!("approvals.class_read"),
        ToolClass::Write => t!("approvals.class_write"),
        ToolClass::Exec => t!("approvals.class_exec"),
        ToolClass::Dangerous => t!("approvals.class_dangerous"),
    }
    .into_owned()
}

fn buttons(
    request: &ApprovalRequest,
    index: usize,
    first_button: Option<FocusHandle>,
    feed: WeakEntity<ApprovalFeed>,
) -> impl IntoElement {
    let id = request.id;
    let button = |name: &'static str, label: String, decision: ApprovalDecision| {
        let feed = feed.clone();
        let element_id = ElementId::NamedInteger(SharedString::new_static(name), index as u64);
        let button =
            Button::new(element_id)
                .label(label)
                .small()
                .on_click(move |_, _, cx: &mut App| {
                    let _gone = feed.update(cx, |feed, cx| feed.answer(id, decision, cx));
                });
        // Tests find the oldest request's buttons by these names.
        if index == 0 {
            button.debug_selector(|| name.to_owned())
        } else {
            button
        }
    };
    let allow = button(
        "approval-allow",
        t!("approvals.allow").into_owned(),
        ApprovalDecision::AllowOnce,
    );
    let allow = if request.class == ToolClass::Dangerous {
        allow.danger()
    } else {
        allow.primary()
    };
    let allow = match first_button {
        Some(focus) => allow.track_focus(&focus),
        None => allow,
    };
    let allow_for = ApprovalDecision::AllowFor {
        minutes: GRANT_MINUTES,
    };
    h_flex()
        .gap_2()
        .child(allow)
        .when(request.grantable, |row| {
            row.child(button(
                "approval-allow-for",
                t!("approvals.allow_for", minutes = GRANT_MINUTES).into_owned(),
                allow_for,
            ))
            .child(button(
                "approval-always",
                t!("approvals.always").into_owned(),
                ApprovalDecision::AllowAlways,
            ))
        })
        .child(button(
            "approval-deny",
            t!("approvals.deny").into_owned(),
            ApprovalDecision::Deny,
        ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_are_highlighted_and_text_is_kept_whole() {
        let pieces = vec![
            DisplayPiece::Text("echo a".into()),
            DisplayPiece::Escape("\\u{202e}".into()),
            DisplayPiece::Text("b".into()),
            DisplayPiece::Escape("\\n".into()),
        ];
        let (text, highlights) = styled_line(&pieces, HighlightStyle::default());
        assert_eq!(text.as_ref(), "echo a\\u{202e}b\\n");
        let ranges: Vec<_> = highlights.into_iter().map(|(range, _)| range).collect();
        assert_eq!(ranges, vec![6..14, 15..17]);
    }
}
