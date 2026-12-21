//! Drawing the key manager's forms: a new key (and its public key once made), and a key file
//! to import.

use super::view::{KeyForm, KeyManager};
use crate::common::{field, muted};
use crate::look::{code_field, text_button, text_field};
use gpui::prelude::FluentBuilder as _;
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Styled, div, px};
use gpui_component::button::ButtonVariants as _;
use gpui_component::switch::Switch;
use gpui_component::{ActiveTheme, h_flex, v_flex};
use rust_i18n::t;

/// The fields do not grow wider than this; a path needs more room than a name.
const FORM_WIDTH: f32 = 520.;

impl KeyManager {
    pub(super) fn render_form(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let import = self.form == KeyForm::Import;
        let fields = v_flex()
            .w_full()
            .max_w(px(FORM_WIDTH))
            .gap_3()
            .p_3()
            .when(import, |this| this.child(self.render_path_field(cx)))
            .child(field(
                t!("keys.label").into_owned(),
                text_field(&self.label_input),
                None,
                cx,
            ))
            .when(import, |this| this.children(self.render_import_options(cx)))
            .child(self.render_form_buttons(import, cx));
        div()
            .flex_none()
            .w_full()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(fields)
    }

    fn render_path_field(&self, cx: &mut Context<Self>) -> Div {
        let browse = text_button("keys-browse", t!("keys.browse").into_owned())
            .on_click(cx.listener(|this, _, window, cx| this.browse(window, cx)));
        let path = code_field(&self.path_input, cx);
        let line = h_flex()
            .gap_2()
            .child(div().flex_1().min_w_0().child(path))
            .child(browse);
        field(t!("keys.path").into_owned(), line, None, cx)
    }

    /// Passphrase and "keep a copy" for an imported key.
    fn render_import_options(&self, cx: &mut Context<Self>) -> [AnyElement; 3] {
        let passphrase = field(
            t!("keys.passphrase").into_owned(),
            text_field(&self.passphrase_input),
            None,
            cx,
        );
        let store_copy = Switch::new("keys-store-copy")
            .checked(self.store_copy)
            .label(t!("keys.store_copy").into_owned())
            .on_click(cx.listener(|this, checked: &bool, _, cx| {
                this.store_copy = *checked;
                cx.notify();
            }));
        [
            passphrase.into_any_element(),
            muted(t!("keys.passphrase_hint").into_owned(), cx)
                .text_xs()
                .into_any_element(),
            store_copy.into_any_element(),
        ]
    }

    fn render_form_buttons(&self, import: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let submit = if import {
            t!("keys.import_submit")
        } else {
            t!("keys.generate_submit")
        };
        h_flex()
            .gap_2()
            .child(
                text_button("keys-submit", submit.into_owned())
                    .primary()
                    .loading(self.busy)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if import {
                            this.import(window, cx)
                        } else {
                            this.generate(cx)
                        }
                    })),
            )
            .child(
                text_button("keys-cancel", t!("common.cancel").into_owned())
                    .ghost()
                    .on_click(cx.listener(|this, _, window, cx| this.close_form(window, cx))),
            )
    }

    /// The public key of the key just made, ready to copy into `authorized_keys`.
    pub(super) fn render_generated(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let (title, public_key) = self.generated.clone()?;
        let theme = cx.theme();
        let (mono, border, paper) = (
            theme.mono_font_family.clone(),
            theme.border,
            theme.secondary,
        );
        let copied = public_key.clone();
        let copy = text_button("keys-copy-generated", t!("keys.copy").into_owned())
            .primary()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.write_clipboard(copied.clone(), cx);
                cx.notify();
            }));
        Some(
            v_flex()
                .flex_none()
                .gap_2()
                .p_3()
                .bg(paper)
                .border_b_1()
                .border_color(border)
                .child(title)
                .child(div().text_sm().font_family(mono).child(public_key))
                .child(h_flex().child(copy)),
        )
    }
}
