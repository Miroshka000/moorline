//! Drawing the key manager's forms: a new key (and its public key once made), and a key file
//! to import.

use super::view::{KeyForm, KeyManager};
use crate::common::{field, muted, small_button};
use gpui::prelude::FluentBuilder as _;
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Styled, div};
use gpui_component::button::ButtonVariants as _;
use gpui_component::input::Input;
use gpui_component::switch::Switch;
use gpui_component::{ActiveTheme, Sizable as _, h_flex, v_flex};
use rust_i18n::t;

impl KeyManager {
    pub(super) fn render_form(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let import = self.form == KeyForm::Import;
        v_flex()
            .gap_3()
            .px_3()
            .py_3()
            .border_b_1()
            .border_color(cx.theme().border)
            .when(import, |this| this.child(self.render_path_field(cx)))
            .child(field(
                t!("keys.label").into_owned(),
                Input::new(&self.label_input).small(),
                None,
                cx,
            ))
            .when(import, |this| this.children(self.render_import_options(cx)))
            .child(self.render_form_buttons(import, cx))
    }

    fn render_path_field(&self, cx: &mut Context<Self>) -> Div {
        let browse = small_button("keys-browse", t!("keys.browse").into_owned())
            .on_click(cx.listener(|this, _, window, cx| this.browse(window, cx)));
        let path = h_flex()
            .gap_2()
            .child(div().flex_1().child(Input::new(&self.path_input).small()))
            .child(browse);
        field(t!("keys.path").into_owned(), path, None, cx)
    }

    /// Passphrase and "keep a copy" for an imported key.
    fn render_import_options(&self, cx: &mut Context<Self>) -> [AnyElement; 3] {
        let passphrase = field(
            t!("keys.passphrase").into_owned(),
            Input::new(&self.passphrase_input).small(),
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
                small_button("keys-submit", submit.into_owned())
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
                small_button("keys-cancel", t!("common.cancel").into_owned())
                    .ghost()
                    .on_click(cx.listener(|this, _, window, cx| this.close_form(window, cx))),
            )
    }

    /// The public key of the key just made, ready to copy into `authorized_keys`.
    pub(super) fn render_generated(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let (title, public_key) = self.generated.clone()?;
        let copy = public_key.clone();
        Some(
            v_flex()
                .gap_2()
                .px_3()
                .py_2()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(div().text_sm().child(title))
                .child(
                    div()
                        .text_xs()
                        .font_family(cx.theme().mono_font_family.clone())
                        .text_color(cx.theme().muted_foreground)
                        .child(public_key),
                )
                .child(h_flex().child(
                    small_button("keys-copy-generated", t!("keys.copy").into_owned()).on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.write_clipboard(copy.clone(), cx);
                            cx.notify();
                        }),
                    ),
                )),
        )
    }
}
