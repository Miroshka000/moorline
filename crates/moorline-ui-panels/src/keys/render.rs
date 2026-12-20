//! Drawing the key manager.

use super::view::{KeyForm, KeyManager, fingerprint_text, kind_text};
use crate::common::{empty_state, field, header, muted, render_notice};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, StatefulInteractiveElement, Styled, Window, div,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::Input;
use gpui_component::switch::Switch;
use gpui_component::{ActiveTheme, Sizable as _, h_flex, v_flex};
use moorline_api::model::{Identity, IdentityKind};
use rust_i18n::t;

impl Render for KeyManager {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = v_flex()
            .id("key-manager")
            .size_full()
            .bg(cx.theme().background);
        self.actions(root, cx)
            .child(self.render_header(cx))
            .children(render_notice(&self.notice, cx))
            .children(self.render_generated(cx))
            .when(self.form != KeyForm::None, |this| {
                this.child(self.render_form(window, cx))
            })
            .child(self.render_list(cx))
    }
}

impl KeyManager {
    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        header(t!("keys.title").into_owned(), cx)
            .child(
                Button::new("keys-generate")
                    .small()
                    .primary()
                    .label(t!("keys.generate").into_owned())
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_form(KeyForm::Generate, window, cx)
                    })),
            )
            .child(
                Button::new("keys-import")
                    .small()
                    .label(t!("keys.import").into_owned())
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_form(KeyForm::Import, window, cx)
                    })),
            )
    }

    fn render_generated(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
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
                .child(
                    h_flex().child(
                        Button::new("keys-copy-generated")
                            .small()
                            .label(t!("keys.copy").into_owned())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.write_clipboard(copy.clone(), cx);
                                cx.notify();
                            })),
                    ),
                ),
        )
    }

    fn render_form(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _ = window;
        let import = self.form == KeyForm::Import;
        let submit_label = if import {
            t!("keys.import_submit")
        } else {
            t!("keys.generate_submit")
        };
        v_flex()
            .gap_3()
            .px_3()
            .py_3()
            .border_b_1()
            .border_color(cx.theme().border)
            .when(import, |this| {
                this.child(field(
                    t!("keys.path").into_owned(),
                    h_flex()
                        .gap_2()
                        .child(div().flex_1().child(Input::new(&self.path_input).small()))
                        .child(
                            Button::new("keys-browse")
                                .small()
                                .label(t!("keys.browse").into_owned())
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.browse(window, cx)),
                                ),
                        ),
                    None,
                    cx,
                ))
            })
            .child(field(
                t!("keys.label").into_owned(),
                Input::new(&self.label_input).small(),
                None,
                cx,
            ))
            .when(import, |this| {
                this.child(field(
                    t!("keys.passphrase").into_owned(),
                    Input::new(&self.passphrase_input).small(),
                    None,
                    cx,
                ))
                .child(muted(t!("keys.passphrase_hint").into_owned(), cx).text_xs())
                .child(
                    Switch::new("keys-store-copy")
                        .checked(self.store_copy)
                        .label(t!("keys.store_copy").into_owned())
                        .on_click(cx.listener(|this, checked: &bool, _, cx| {
                            this.store_copy = *checked;
                            cx.notify();
                        })),
                )
            })
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("keys-submit")
                            .small()
                            .primary()
                            .loading(self.busy)
                            .label(submit_label.into_owned())
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if import {
                                    this.import(window, cx)
                                } else {
                                    this.generate(cx)
                                }
                            })),
                    )
                    .child(
                        Button::new("keys-cancel")
                            .small()
                            .ghost()
                            .label(t!("common.cancel").into_owned())
                            .on_click(
                                cx.listener(|this, _, window, cx| this.close_form(window, cx)),
                            ),
                    ),
            )
    }

    fn render_list(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.identities.is_empty() {
            let generate =
                Button::new("keys-empty-generate")
                    .small()
                    .primary()
                    .label(t!("keys.generate").into_owned())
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
            .map(|(index, identity)| self.render_row(index, identity, cx).into_any_element())
            .collect();
        let list = div().id("keys-list").flex_1().overflow_y_scroll();
        self.list_actions(list, cx)
            .children(rows)
            .into_any_element()
    }

    fn render_row(
        &self,
        index: usize,
        identity: &Identity,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let selected = self.cursor == Some(index);
        let used_by = self.used_by(identity.id);
        let id = identity.id;
        let copyable = matches!(
            identity.kind,
            IdentityKind::StoredKey { .. }
                | IdentityKind::Certificate { .. }
                | IdentityKind::KeyFile { .. }
        );
        let confirm = self.confirm_delete == Some(id);
        let row_identity = identity.clone();
        h_flex()
            .id(SharedString::from(format!("key-{id}")))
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
            .child(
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
                    .children(fingerprint_text(&identity.kind).map(|fp| {
                        muted(fp, cx)
                            .text_xs()
                            .font_family(cx.theme().mono_font_family.clone())
                    }))
                    .when(!used_by.is_empty(), |this| {
                        this.child(
                            muted(
                                t!("keys.used_by", hosts = used_by.join(", ")).into_owned(),
                                cx,
                            )
                            .text_xs(),
                        )
                    }),
            )
            .when(copyable && !confirm, |this| {
                this.child(
                    Button::new(SharedString::from(format!("key-copy-{id}")))
                        .small()
                        .label(t!("keys.copy").into_owned())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.copy_public_key(&row_identity, cx)
                        })),
                )
            })
            .map(|this| {
                if confirm {
                    this.child(muted(t!("keys.confirm_delete").into_owned(), cx))
                        .child(
                            Button::new(SharedString::from(format!("key-delete-yes-{id}")))
                                .small()
                                .danger()
                                .label(t!("common.delete").into_owned())
                                .on_click(cx.listener(move |this, _, _, cx| this.delete(id, cx))),
                        )
                        .child(
                            Button::new(SharedString::from(format!("key-delete-no-{id}")))
                                .small()
                                .ghost()
                                .label(t!("common.cancel").into_owned())
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.confirm_delete = None;
                                    cx.notify();
                                })),
                        )
                } else {
                    this.child(
                        Button::new(SharedString::from(format!("key-delete-{id}")))
                            .small()
                            .ghost()
                            .label(t!("common.delete").into_owned())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.confirm_delete = Some(id);
                                cx.notify();
                            })),
                    )
                }
            })
    }
}
