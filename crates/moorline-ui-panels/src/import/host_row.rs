//! A host of the config: whether to take it, where it leads and what to know before that.

use super::plan::ImportChoice;
use super::view::ImportWizard;
use crate::common::element_id;
use crate::look::{
    CheckBox, Column, Touch, cell, host_address, mono_text, quiet_text, row_line, row_note,
    table_row, table_titles,
};
use gpui::{
    AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, div,
    prelude::FluentBuilder as _,
};
use gpui_component::ActiveTheme;
use moorline_api::model::{Host, ProxySpec};
use rust_i18n::t;

const NAME: Column = Column::Share(1.);
const ADDRESS: Column = Column::Share(1.4);
const NOTE: Column = Column::Share(1.);

impl ImportWizard {
    pub(super) fn host_titles(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let title = |key: &str| SharedString::from(t!(key).into_owned());
        table_titles(
            [
                (NAME, title("import.hosts")),
                (ADDRESS, title("hosts.address")),
                (NOTE, SharedString::default()),
            ],
            cx,
        )
    }

    pub(super) fn render_host(
        &self,
        choice: &ImportChoice,
        index: usize,
        host: &Host,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let wizard = cx.weak_entity();
        let check = CheckBox::new(
            element_id("import-host", index),
            host.label.clone(),
            choice.hosts.contains(&index),
            move |_, _, cx| {
                let _closed = wizard.update(cx, |wizard, cx| {
                    if let Some(choice) = wizard.choice.as_mut() {
                        choice.toggle_host(index);
                        cx.notify();
                    }
                });
            },
        );
        let line = row_line()
            .child(cell(NAME).child(check))
            .child(cell(ADDRESS).child(mono_text(host_address(host), cx)))
            .child(cell(NOTE).child(quiet_text(notes(choice, index, host), cx)));
        table_row(
            element_id("import-row", index),
            false,
            &Touch::default(),
            cx,
        )
        .child(line)
        .when_some(proxy_command(host), |row, command| {
            // Runs on this machine at every connect: shown in full before it is saved.
            let warning = div()
                .text_sm()
                .text_color(cx.theme().warning)
                .child(t!("import.proxy_command", command = command).into_owned());
            row.child(row_note().child(warning))
        })
        .into_any_element()
    }
}

/// Which hosts it goes through, and whether the vault has it already.
fn notes(choice: &ImportChoice, index: usize, host: &Host) -> String {
    let jumps: Vec<&str> = host
        .jump_hosts
        .iter()
        .filter_map(|id| choice.preview.hosts.iter().find(|h| h.id == *id))
        .map(|h| h.label.as_str())
        .collect();
    let via = (!jumps.is_empty()).then(|| t!("import.via", hosts = jumps.join(" → ")).into_owned());
    let saved = choice
        .duplicates
        .contains_key(&index)
        .then(|| t!("import.already_saved").into_owned());
    via.into_iter().chain(saved).collect::<Vec<_>>().join(" · ")
}

fn proxy_command(host: &Host) -> Option<&str> {
    match &host.proxy {
        Some(ProxySpec::Command { command }) => Some(command),
        Some(ProxySpec::Socks5(_) | ProxySpec::Http(_)) | None => None,
    }
}
