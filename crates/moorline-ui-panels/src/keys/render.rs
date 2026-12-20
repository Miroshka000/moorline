//! Drawing the key manager.

use super::texts::{fingerprint_text, kind_text};
use super::view::{KeyForm, KeyManager};
use crate::common::{
    confirm_row, element_id, empty_state, header, muted, render_notice, small_button,
};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::{ActiveTheme, h_flex, v_flex};
use moorline_api::model::{Identity, IdentityKind};
use rust_i18n::t;

impl Render for KeyManager {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = v_flex()
            .id("key-manager")
            .size_full()
            .bg(cx.theme().background);
        self.actions(root, cx)
            .child(self.render_header(cx))
            .children(render_notice(&self.notice, cx))
            .children(self.render_generated(cx))
            .when(self.form != KeyForm::None, |this| {
                this.child(self.render_form(cx))
            })
            .child(self.render_list(cx))
    }
}

impl KeyManager {
    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        header(t!("keys.title").into_owned(), cx)
            .child(
                small_button("keys-generate", t!("keys.generate").into_owned())
                    .primary()
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_form(KeyForm::Generate, window, cx)
                    })),
            )
            .child(
                small_button("keys-import", t!("keys.import").into_owned()).on_click(
                    cx.listener(|this, _, window, cx| this.open_form(KeyForm::Import, window, cx)),
                ),
            )
    }

    fn render_list(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.identities.is_empty() {
            let generate =
                small_button("keys-empty-generate", t!("keys.generate").into_owned())
                    .primary()
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_form(KeyForm::Generate, window, cx)
                    }));
            return empty_state(
                t!("keys.empty").into_owned(),
                Some(generate.into_any_element()),
                cx,
            )
            .into_any_element();
        }
        let rows: Vec<AnyElement> = self
            .identities
            .iter()
            .enumerate()
            .map(|(index, identity)| self.render_row(index, identity, cx))
            .collect();
        let list = div().id("keys-list").flex_1().overflow_y_scroll();
        self.list_actions(list, cx)
            .children(rows)
            .into_any_element()
    }

    fn render_row(&self, index: usize, identity: &Identity, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.cursor == Some(index);
        h_flex()
            .id(element_id("key", identity.id))
            .w_full()
            .gap_3()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(cx.theme().border)
            .when(selected, |this| this.bg(cx.theme().list_active))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.cursor = Some(index);
                window.focus(&this.list_focus, cx);
                cx.notify();
            }))
            .child(self.render_row_text(identity, cx))
            .child(self.render_row_actions(identity, cx))
            .into_any_element()
    }

    /// Name, kind, fingerprint and the hosts that use the identity.
    fn render_row_text(&self, identity: &Identity, cx: &mut Context<Self>) -> impl IntoElement {
        let used_by = self.used_by(identity.id);
        v_flex()
            .flex_1()
            .min_w_0()
            .gap_1()
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .truncate()
                    .child(identity.label.clone()),
            )
            .child(muted(kind_text(&identity.kind), cx).truncate())
            .children(fingerprint_text(&identity.kind).map(|fingerprint| {
                muted(fingerprint, cx)
                    .text_xs()
                    .font_family(cx.theme().mono_font_family.clone())
            }))
            .when(!used_by.is_empty(), |this| {
                let hosts = used_by.join(", ");
                this.child(muted(t!("keys.used_by", hosts = hosts).into_owned(), cx).text_xs())
            })
    }

    fn render_row_actions(&self, identity: &Identity, cx: &mut Context<Self>) -> AnyElement {
        let id = identity.id;
        if self.confirm_delete == Some(id) {
            return confirm_row(
                &format!("key-delete-{id}"),
                t!("keys.confirm_delete").into_owned(),
                t!("common.delete").into_owned(),
                cx.listener(move |this, _, _, cx| this.delete(id, cx)),
                cx.listener(|this, _, _, cx| {
                    this.confirm_delete = None;
                    cx.notify();
                }),
            )
            .into_any_element();
        }
        let delete = small_button(
            element_id("key-delete", id),
            t!("common.delete").into_owned(),
        )
        .ghost()
        .on_click(cx.listener(move |this, _, _, cx| {
            this.confirm_delete = Some(id);
            cx.notify();
        }));
        h_flex()
            .gap_1()
            .children(copy_button(identity, cx))
            .child(delete)
            .into_any_element()
    }
}

/// "Copy public key" for identities that have one.
fn copy_button(identity: &Identity, cx: &mut Context<KeyManager>) -> Option<Button> {
    let copyable = matches!(
        identity.kind,
        IdentityKind::StoredKey { .. }
            | IdentityKind::Certificate { .. }
            | IdentityKind::KeyFile { .. }
    );
    let copied = identity.clone();
    copyable.then(|| {
        small_button(
            element_id("key-copy", identity.id),
            t!("keys.copy").into_owned(),
        )
        .on_click(cx.listener(move |this, _, _, cx| this.copy_public_key(&copied, cx)))
    })
}
