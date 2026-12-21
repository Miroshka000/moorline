//! A key or password in the list: its name, kind, whole fingerprint, the hosts that use it, copy,
//! show and delete.

use super::reveal::SHOWN_FOR;
use super::texts::{kind_text, proof_text};
use super::view::KeyManager;
use crate::common::{HostLines, confirm_row, element_id};
use crate::look::{
    Column, IconName, SoftButton, Touch, cell, end_cell, icon_button, mono_text, quiet_text,
    row_end, row_line, row_note, table_row, table_titles, text_button, unfold,
};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, div,
};
use gpui_component::tooltip::Tooltip;
use gpui_component::{ActiveTheme as _, h_flex};
use moorline_api::model::{Host, Identity, IdentityKind};
use rust_i18n::t;

const NAME: Column = Column::Share(1.2);
const KIND: Column = Column::Fixed(170.);
/// `SHA256:` and 43 characters.
const PROOF: Column = Column::Fixed(372.);
const HOSTS: Column = Column::Share(1.);
/// Copy, show and delete.
const BUTTONS: u8 = 3;
/// What stands where a password is not shown: as long for every one.
const HIDDEN: &str = "••••••••••";
/// Hosts named in a row; the tooltip lists the others too.
const HOSTS_NAMED: usize = 2;

impl KeyManager {
    pub(super) fn render_titles(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let title = |key: &str| SharedString::from(t!(key).into_owned());
        table_titles(
            [
                (NAME, title("keys.label")),
                (KIND, title("keys.kind")),
                (PROOF, title("keys.proof")),
                (HOSTS, title("keys.used_by")),
                (Column::actions(BUTTONS), SharedString::default()),
            ],
            cx,
        )
    }

    /// One line in columns or, in a narrow window, the name over the fingerprint and the hosts.
    pub(super) fn render_row(
        &self,
        index: usize,
        identity: &Identity,
        columns: bool,
        lines: &HostLines,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let selected = self.cursor == Some(index);
        let name = div()
            .font_weight(FontWeight::MEDIUM)
            .child(identity.label.clone());
        let kind = quiet_text(kind_text(&identity.kind), cx).text_sm();
        let proof = match &identity.kind {
            IdentityKind::Password => Some(quiet_text(HIDDEN, cx)),
            kind => proof_text(kind).map(|proof| mono_text(proof, cx)),
        };
        let used_by = self.used_by(identity.id);
        let hosts = (!used_by.is_empty()).then(|| hosts_cell(index, &used_by, lines, cx));
        let touch = Touch::default();
        let buttons = self.row_buttons(index, identity, cx);
        let buttons = end_cell(BUTTONS).child(row_end(&touch, selected, None, buttons));
        let row = table_row(element_id("key", identity.id), selected, &touch, cx).on_click(
            cx.listener(move |this, _, window, cx| {
                this.cursor = Some(index);
                window.focus(&this.list_focus, cx);
                cx.notify();
            }),
        );
        let row = if columns {
            row.child(
                row_line()
                    .child(cell(NAME).child(name))
                    .child(cell(KIND).child(kind))
                    .child(cell(PROOF).children(proof))
                    .child(cell(HOSTS).children(hosts))
                    .child(buttons),
            )
        } else {
            row.child(
                row_line()
                    .child(cell(NAME).child(name))
                    .child(kind.flex_none())
                    .child(buttons),
            )
            .children(proof.map(|proof| row_note().child(proof)))
            .children(hosts.map(|hosts| row_note().child(hosts)))
        };
        row.child(unfold("password", self.render_password(identity, cx)))
            .child(unfold("question", self.render_question(identity, cx)))
            .into_any_element()
    }

    /// Copy the public key or the password, show the password, delete. Tests find the first two as
    /// `key-copy-<index>` and `key-show-<index>`.
    fn row_buttons(
        &self,
        index: usize,
        identity: &Identity,
        cx: &mut Context<Self>,
    ) -> Vec<SoftButton> {
        let id = identity.id;
        let delete = icon_button(
            element_id("key-delete", id),
            IconName::Trash,
            t!("common.delete").into_owned(),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.confirm_delete = Some(id);
            cx.notify();
        }));
        self.copy_button(index, identity, cx)
            .into_iter()
            .chain(self.show_button(index, identity, cx))
            .chain([delete])
            .collect()
    }

    fn copy_button(
        &self,
        index: usize,
        identity: &Identity,
        cx: &mut Context<Self>,
    ) -> Option<SoftButton> {
        let tip = match identity.kind {
            IdentityKind::Agent { .. } => return None,
            IdentityKind::Password if !self.may_show(identity) => return None,
            IdentityKind::Password => t!("keys.copy_password"),
            _ => t!("keys.copy"),
        };
        let (id, copied) = (element_id("key-copy", identity.id), identity.clone());
        let copy = icon_button(id, IconName::Copy, tip.into_owned())
            .debug_selector(move || format!("key-copy-{index}"));
        Some(
            copy.on_click(cx.listener(move |this, _, _, cx| match copied.kind {
                IdentityKind::Password => this.copy_password(&copied, cx),
                _ => this.copy_public_key(&copied, cx),
            })),
        )
    }

    /// The eye, where the vault may hold a password or a passphrase.
    fn show_button(
        &self,
        index: usize,
        identity: &Identity,
        cx: &mut Context<Self>,
    ) -> Option<SoftButton> {
        if !self.may_show(identity) {
            return None;
        }
        let shown = self.shown_password(identity.id).is_some();
        let (icon, tip) = match (shown, &identity.kind) {
            (true, _) => (IconName::EyeOff, t!("keys.hide_password")),
            (false, IdentityKind::Password) => (IconName::Eye, t!("keys.show_password")),
            (false, _) => (IconName::Eye, t!("keys.show_passphrase")),
        };
        let asked = identity.clone();
        Some(
            icon_button(element_id("key-show", identity.id), icon, tip.into_owned())
                .debug_selector(move || format!("key-show-{index}"))
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_password(&asked, cx))),
        )
    }

    /// The password itself, whole, under its row.
    fn render_password(&self, identity: &Identity, cx: &mut Context<Self>) -> Option<Div> {
        let secret = self.shown_password(identity.id)?;
        let theme = cx.theme();
        let text = div()
            .min_w_0()
            .font_family(theme.mono_font_family.clone())
            .child(SharedString::from(secret.expose().to_owned()));
        let hint = t!("keys.hides_itself", seconds = SHOWN_FOR.as_secs()).into_owned();
        let copied = identity.clone();
        let copy = text_button(
            element_id("key-shown-copy", identity.id),
            t!("common.copy").into_owned(),
        )
        .on_click(cx.listener(move |this, _, _, cx| this.copy_password(&copied, cx)));
        Some(
            row_note().child(
                h_flex()
                    .gap_3()
                    .child(text)
                    .child(copy)
                    .child(quiet_text(hint, cx)),
            ),
        )
    }

    fn render_question(&self, identity: &Identity, cx: &mut Context<Self>) -> Option<Div> {
        let id = identity.id;
        (self.confirm_delete == Some(id)).then(|| {
            row_note().child(confirm_row(
                &format!("key-delete-{id}"),
                t!("keys.confirm_delete").into_owned(),
                t!("common.delete").into_owned(),
                cx.listener(move |this, _, _, cx| this.delete(id, cx)),
                cx.listener(|this, _, _, cx| {
                    this.confirm_delete = None;
                    cx.notify();
                }),
            ))
        })
    }
}

/// The first hosts that use a key, with their lines, and how many more there are.
fn hosts_cell(
    index: usize,
    hosts: &[&Host],
    lines: &HostLines,
    cx: &Context<KeyManager>,
) -> impl IntoElement + use<> {
    let named = hosts.iter().take(HOSTS_NAMED);
    let more = hosts.len().saturating_sub(HOSTS_NAMED);
    let labels: Vec<&str> = hosts.iter().map(|host| host.label.as_str()).collect();
    let all = SharedString::from(labels.join(", "));
    h_flex()
        .id(element_id("key-hosts", index))
        .min_w_0()
        .gap_3()
        .text_sm()
        .children(named.map(|host| lines.name(host, cx)))
        .when(more > 0, |cell| {
            cell.child(quiet_text(format!("+{more}"), cx).flex_none())
                .tooltip(move |window, cx| Tooltip::new(all.clone()).build(window, cx))
        })
}
