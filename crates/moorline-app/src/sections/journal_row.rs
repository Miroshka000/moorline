//! A record of the journal: when, who, where, what, and how it ended.

use super::{action_words, client_name, outcome_text};
use crate::approvals::escape_hidden;
use crate::hosts::HostDirectory;
use gpui::{
    AnyElement, App, Div, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, div, prelude::FluentBuilder as _,
};
use gpui_component::tooltip::Tooltip;
use gpui_component::{ActiveTheme as _, h_flex};
use moorline_api::ids::HostId;
use moorline_api::model::{AuditEntry, AuditOutcome, NewAuditEntry};
use moorline_ui_panels::look::{
    Column, Touch, cell, format_date, host_color, host_mark, mono_text, quiet_text, row_line,
    row_note, table_row, table_titles,
};
use rust_i18n::t;

const TIME: Column = Column::Fixed(122.);
const CLIENT: Column = Column::Fixed(124.);
const HOST: Column = Column::Fixed(140.);
const ACTION: Column = Column::Share(1.);
const OUTCOME: Column = Column::Fixed(150.);

/// The titles above the records.
pub(super) fn journal_titles(cx: &App) -> Div {
    let title = |key: &str| SharedString::from(t!(key).into_owned());
    table_titles(
        [
            (TIME, title("audit.time")),
            (CLIENT, title("audit.client")),
            (HOST, title("audit.host")),
            (ACTION, title("audit.action")),
            (OUTCOME, title("audit.outcome")),
        ],
        cx,
    )
}

/// One line in columns or, in a narrow window, the action under the rest.
pub(super) fn journal_row(
    entry: &AuditEntry,
    columns: bool,
    directory: &HostDirectory,
    cx: &App,
) -> AnyElement {
    let record = &entry.record;
    let row = table_row(
        SharedString::from(format!("audit-{}", entry.seq)),
        false,
        &Touch::default(),
        cx,
    );
    let (time, client) = (time_cell(entry, cx), client_cell(record));
    let (hosts, action) = (hosts_cell(record, directory, cx), action_cell(record, cx));
    let outcome = div()
        .text_sm()
        .text_color(outcome_color(&record.outcome, cx))
        .child(outcome_text(&record.outcome));
    let row = if columns {
        row.child(
            row_line()
                .child(cell(TIME).child(time))
                .child(cell(CLIENT).child(client))
                .child(cell(HOST).child(hosts))
                .child(cell(ACTION).child(action))
                .child(cell(OUTCOME).child(outcome)),
        )
    } else {
        row.child(
            row_line()
                .child(time)
                .child(client)
                .child(hosts)
                .child(div().flex_1())
                .child(outcome.flex_none()),
        )
        .child(row_note().child(action))
    };
    row.when_some(failure(&record.outcome), |row, reason| {
        let reason = div()
            .text_sm()
            .text_color(cx.theme().danger)
            .child(escape_hidden(reason));
        row.child(row_note().child(reason))
    })
    .into_any_element()
}

/// Local time to the minute; the tooltip has the second and the offset.
fn time_cell(entry: &AuditEntry, cx: &App) -> impl IntoElement + use<> {
    let local = entry.record.at.with_timezone(&chrono::Local);
    let exact = SharedString::from(local.format("%Y-%m-%d %H:%M:%S %:z").to_string());
    quiet_text(format_date(entry.record.at), cx)
        .id(SharedString::from(format!("audit-time-{}", entry.seq)))
        .tooltip(move |window, cx| Tooltip::new(exact.clone()).build(window, cx))
}

fn client_cell(record: &NewAuditEntry) -> Div {
    div()
        .min_w_0()
        .truncate()
        .text_sm()
        .child(client_name(&record.client))
}

/// The hosts of the call, each with its line; one that is gone by its id.
fn hosts_cell(record: &NewAuditEntry, directory: &HostDirectory, cx: &App) -> Div {
    let named = |id: &HostId| match directory.host(*id) {
        Some(host) => h_flex()
            .gap_2()
            .child(host_mark(host_color(host, cx), directory.line(*id)))
            .child(escape_hidden(&host.label)),
        None => quiet_text(id.to_string(), cx),
    };
    h_flex()
        .min_w_0()
        .gap_3()
        .text_sm()
        .children(record.hosts.iter().map(named))
}

/// The tool and what it was given, or the user's change in words.
fn action_cell(record: &NewAuditEntry, cx: &App) -> Div {
    let action = action_words(record);
    h_flex()
        .min_w_0()
        .gap_2()
        .child(quiet_text(action.what, cx).flex_none().text_sm())
        .child(match action.verbatim {
            true => mono_text(action.details, cx),
            false => div().min_w_0().truncate().text_sm().child(action.details),
        })
}

fn failure(outcome: &AuditOutcome) -> Option<&str> {
    match outcome {
        AuditOutcome::Error { message } if !message.is_empty() => Some(message),
        _ => None,
    }
}

/// What went through is quiet, what the user allowed stands out, what did not run is red.
fn outcome_color(outcome: &AuditOutcome, cx: &App) -> Hsla {
    let theme = cx.theme();
    match outcome {
        AuditOutcome::Ok => theme.muted_foreground,
        AuditOutcome::ApprovedByUser => theme.foreground,
        AuditOutcome::Error { .. }
        | AuditOutcome::DeniedByPolicy
        | AuditOutcome::DeniedByUser
        | AuditOutcome::ApprovalTimedOut
        | AuditOutcome::Cancelled => theme.danger,
    }
}
