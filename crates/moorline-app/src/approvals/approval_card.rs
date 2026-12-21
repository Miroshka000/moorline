use super::{ApprovalFeed, FeedItem, card_buttons, escape_hidden, time_left};
use crate::hosts::HostDirectory;
use gpui::{
    App, Div, ElementId, FontWeight, HighlightStyle, Hsla, InteractiveElement, IntoElement,
    ParentElement, SharedString, Stateful, StatefulInteractiveElement, Styled, StyledText,
    UnderlineStyle, WeakEntity, div, prelude::FluentBuilder as _, px,
};
use gpui_component::scroll::{Scrollbar, ScrollbarMode};
use gpui_component::{ActiveTheme as _, h_flex, v_flex};
use moorline_api::agent::{ApprovalHost, ApprovalRequest, AskReason, ToolClass};
use moorline_api::ids::ApprovalId;
use moorline_ui_panels::look::{host_color, host_mark};
use rust_i18n::t;

/// Tallest the command box grows before it scrolls; the command is never cut, and a visible
/// scrollbar shows there is more.
const DETAIL_MAX_HEIGHT: f32 = 180.;
/// Width of the hosts' column, and the least the command gets before the buttons go below it.
const HOSTS_WIDTH: f32 = 112.;
const COMMAND_MIN_WIDTH: f32 = 280.;

/// What a card needs besides its request.
pub struct CardContext {
    /// Place in the feed, oldest first; tests find buttons by it.
    pub index: usize,
    /// Answers are taken; the buttons are disabled otherwise (see `ARMING_DELAY`).
    pub armed: bool,
    pub feed: WeakEntity<ApprovalFeed>,
}

/// One waiting request in one line: the hosts, the exact command with who asks and why under it,
/// and the answers. The line on top gets shorter as the time for the answer runs out.
///
/// Element ids follow the request, not its place: a card that slides up starts scrolled to the
/// top of its own command, never at the offset of the card answered before it.
pub fn approval_card(
    item: &FeedItem,
    card: &CardContext,
    directory: &HostDirectory,
    cx: &App,
) -> Stateful<Div> {
    let request = &item.request;
    let theme = cx.theme();
    let content = h_flex()
        .flex_wrap()
        .items_start()
        .gap_x_4()
        .gap_y_2()
        .px_3()
        .py_2p5()
        .child(hosts(&request.hosts, directory, cx))
        .child(
            v_flex()
                .flex_1()
                .min_w(px(COMMAND_MIN_WIDTH))
                .gap_1()
                .child(detail_box(item, cx))
                .child(who_and_why(item, cx))
                .when(!request.local_paths.is_empty(), |column| {
                    column.child(local_paths(request, cx))
                }),
        )
        .child(card_buttons(item, card, cx));
    v_flex()
        .id(element_id("approval-card", request.id))
        .track_focus(&item.card_focus)
        .relative()
        .border_t_1()
        .border_color(theme.border)
        .child(time_left(item, cx))
        .child(content)
}

/// An element id unique to the request.
pub(super) fn element_id(name: &str, id: ApprovalId) -> ElementId {
    ElementId::Name(SharedString::from(format!("{name}-{id}")))
}

/// The hosts the call touches, each with its line: the first thing to check before an answer.
fn hosts(hosts: &[ApprovalHost], directory: &HostDirectory, cx: &App) -> Div {
    let names = hosts.iter().map(|asked| {
        let color = directory
            .host(asked.id)
            .map_or(cx.theme().muted_foreground, |host| host_color(host, cx));
        h_flex()
            .gap_2p5()
            .child(host_mark(color, directory.line(asked.id)))
            .child(
                div()
                    .min_w_0()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(escape_hidden(&asked.label)),
            )
    });
    v_flex()
        .flex_none()
        .w(px(HOSTS_WIDTH))
        .gap_1()
        .children(names)
}

/// The command or path exactly as it will run: escapes stand out in the warning color, each
/// escaped newline ends a line, long lines wrap, a tall command scrolls.
fn detail_box(item: &FeedItem, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let escape_style = HighlightStyle {
        color: Some(theme.warning),
        underline: Some(UnderlineStyle {
            thickness: px(1.),
            color: Some(theme.warning),
            wavy: false,
        }),
        ..HighlightStyle::default()
    };
    let lines = item.lines.iter().map(|(text, escapes)| {
        let highlights = escapes
            .iter()
            .map(|range| (range.clone(), escape_style))
            .collect::<Vec<_>>();
        div()
            .min_h(px(1.))
            .child(StyledText::new(text.clone()).with_highlights(highlights))
    });
    let id = item.request.id;
    let text = v_flex()
        .id(element_id("approval-detail", id))
        .track_scroll(&item.detail_scroll)
        .max_h(px(DETAIL_MAX_HEIGHT))
        .overflow_y_scroll()
        .pr_4()
        .font_family(theme.mono_font_family.clone())
        .text_size(theme.mono_font_size)
        .children(lines);
    div().relative().child(text).child(
        Scrollbar::vertical(&item.detail_scroll)
            .id(element_id("approval-detail-scrollbar", id))
            .mode(ScrollbarMode::Always),
    )
}

/// `claude-code · exec · a dangerous action`: who asks, with which tool, and why it is asked
/// about; hidden characters in the command are named here too.
fn who_and_why(item: &FeedItem, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let request = &item.request;
    let quiet = theme.muted_foreground;
    let mut facts: Vec<(String, Hsla)> = vec![
        (escape_hidden(&request.client), quiet),
        (request.tool.as_str().to_owned(), quiet),
    ];
    if request.reasons.is_empty() {
        facts.push((class_label(request.class).to_lowercase(), quiet));
    }
    facts.extend(request.reasons.iter().map(|reason| {
        let color = match reason {
            AskReason::Dangerous => theme.danger,
            AskReason::Rule(_) | AskReason::SensitivePath(_) | AskReason::CodePath(_) => {
                theme.warning
            }
        };
        (reason_text(reason), color)
    }));
    if item.hides_characters() {
        facts.push((
            t!("approvals.hidden_characters").into_owned(),
            theme.warning,
        ));
    }
    let last = facts.len() - 1;
    h_flex()
        .flex_wrap()
        .gap_x_1p5()
        .text_xs()
        .text_color(quiet)
        .children(facts.into_iter().enumerate().map(|(index, (text, color))| {
            h_flex()
                .gap_1p5()
                .child(div().text_color(color).child(text))
                .when(index < last, |fact| fact.child("·"))
        }))
}

fn local_paths(request: &ApprovalRequest, cx: &App) -> impl IntoElement {
    let paths = request.local_paths.iter().map(|path| {
        div()
            .font_family(cx.theme().mono_font_family.clone())
            .child(escape_hidden(path))
    });
    v_flex()
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(t!("approvals.local_files").into_owned())
        .children(paths)
}

/// Why a request asks, in a few words.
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

/// The class of a call as the card names it.
pub fn class_label(class: ToolClass) -> String {
    match class {
        ToolClass::Read => t!("approvals.class_read"),
        ToolClass::Write => t!("approvals.class_write"),
        ToolClass::Exec => t!("approvals.class_exec"),
        ToolClass::Dangerous => t!("approvals.class_dangerous"),
    }
    .into_owned()
}
