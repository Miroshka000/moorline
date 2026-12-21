//! Drawing the import wizard: the file, what it holds, and the button that takes it.

use super::plan::ImportChoice;
use super::view::ImportWizard;
use crate::common::{element_id, empty_state, muted, render_notice};
use crate::look::{
    CheckBox, code_field, mono_text, page_bar, soft_scroll, table_titles, text_button,
};
use gpui::{
    AnyElement, App, Context, InteractiveElement, IntoElement, ParentElement, Render, SharedString,
    Styled, Window, div,
};
use gpui_component::button::ButtonVariants as _;
use gpui_component::{ActiveTheme, v_flex};
use rust_i18n::t;

impl Render for ImportWizard {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = v_flex()
            .id("import-wizard")
            .size_full()
            .bg(cx.theme().background);
        let body = match (&self.choice, self.done) {
            (Some(choice), _) => self.render_preview(choice, cx),
            (None, Some((hosts, keys))) => self.render_done(hosts, keys, cx),
            (None, None) => empty_state(t!("import.intro").into_owned(), cx).into_any_element(),
        };
        self.wire_actions(root, cx)
            .child(self.render_path_bar(cx))
            .child(render_notice("notice", &self.notice, cx))
            .child(body)
    }
}

impl ImportWizard {
    /// The config file to read, "Browse…" and "Preview".
    fn render_path_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let path = code_field(&self.path_input, cx);
        let browse = text_button("import-browse", t!("keys.browse").into_owned())
            .ghost()
            .on_click(cx.listener(|this, _, window, cx| this.browse(window, cx)));
        // Once the file is read the next step is the import below, not reading it again.
        let first = self.choice.is_none() && self.done.is_none();
        let preview = text_button("import-preview", t!("import.preview").into_owned())
            .loading(self.busy && self.choice.is_none())
            .on_click(cx.listener(|this, _, _, cx| this.preview(cx)));
        let preview = if first { preview.primary() } else { preview };
        page_bar(cx)
            .child(div().flex_1().min_w_0().child(path))
            .child(browse)
            .child(preview)
    }

    fn render_preview(&self, choice: &ImportChoice, cx: &mut Context<Self>) -> AnyElement {
        let hosts: Vec<AnyElement> = (choice.preview.hosts.iter().enumerate())
            .map(|(index, host)| self.render_host(choice, index, host, cx))
            .collect();
        v_flex()
            .flex_1()
            .min_h_0()
            .child(soft_scroll(
                div()
                    .id("import-preview-list")
                    .flex_1()
                    .min_h_0()
                    .child(self.host_titles(cx))
                    .children(hosts)
                    .children(self.render_key_files(choice, cx))
                    .children(render_warnings(choice, cx)),
            ))
            .child(self.render_footer(choice, cx))
            .into_any_element()
    }

    /// The key files `IdentityFile` names, each with a checkbox.
    fn render_key_files(
        &self,
        choice: &ImportChoice,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if choice.preview.key_files.is_empty() {
            return None;
        }
        let boxes: Vec<AnyElement> = (choice.preview.key_files.iter().enumerate())
            .map(|(index, path)| {
                let wizard = cx.weak_entity();
                let toggle = move |_, _: &mut Window, cx: &mut App| {
                    let _closed = wizard.update(cx, |wizard, cx| {
                        if let Some(choice) = wizard.choice.as_mut() {
                            choice.toggle_key_file(index);
                            cx.notify();
                        }
                    });
                };
                let taken = choice.key_files.contains(&index);
                let check =
                    CheckBox::new(element_id("import-key", index), path.clone(), taken, toggle);
                mono_text("", cx).child(check).into_any_element()
            })
            .collect();
        let list = v_flex().gap_2().px_3().py_2().children(boxes);
        Some(
            v_flex()
                .child(one_title(t!("import.key_files").into_owned(), cx))
                .child(list),
        )
    }

    fn render_footer(&self, choice: &ImportChoice, cx: &mut Context<Self>) -> impl IntoElement {
        let hosts = choice.hosts_to_save().0.len();
        let keys = choice.key_files.len();
        page_bar(cx)
            .border_b_0()
            .border_t_1()
            .child(
                text_button(
                    "import-submit",
                    t!("import.submit", hosts = hosts, keys = keys).into_owned(),
                )
                .primary()
                .loading(self.busy)
                .on_click(cx.listener(|this, _, _, cx| this.import(cx))),
            )
            .child(
                text_button("import-close", t!("common.close").into_owned())
                    .ghost()
                    .on_click(cx.listener(|this, _, _, cx| this.close(cx))),
            )
    }

    fn render_done(&self, hosts: usize, keys: usize, cx: &mut Context<Self>) -> AnyElement {
        let finish = text_button("import-done", t!("import.done_button").into_owned())
            .primary()
            .on_click(cx.listener(|this, _, _, cx| this.close(cx)));
        v_flex()
            .items_start()
            .gap_3()
            .p_3()
            .child(t!("import.done", hosts = hosts, keys = keys).into_owned())
            .child(finish)
            .into_any_element()
    }
}

/// What the config holds that Moorline does not import (`Match` and the like).
fn render_warnings(
    choice: &ImportChoice,
    cx: &mut Context<ImportWizard>,
) -> Option<impl IntoElement + use<>> {
    if choice.preview.warnings.is_empty() {
        return None;
    }
    let lines: Vec<_> = (choice.preview.warnings.iter())
        .map(|warning| muted(warning.clone(), cx))
        .collect();
    Some(
        v_flex()
            .child(one_title(t!("import.warnings").into_owned(), cx))
            .child(v_flex().gap_1().px_3().py_2().children(lines)),
    )
}

/// The title of a list with a single column.
fn one_title(title: String, cx: &Context<ImportWizard>) -> impl IntoElement + use<> {
    table_titles(
        [(crate::look::Column::Share(1.), SharedString::from(title))],
        cx,
    )
}
