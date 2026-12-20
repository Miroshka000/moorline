//! Drawing the import wizard.

use super::plan::ImportChoice;
use super::view::ImportWizard;
use crate::common::{element_id, empty_state, header, muted, render_notice, section, small_button};
use gpui::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::checkbox::Checkbox;
use gpui_component::input::Input;
use gpui_component::{ActiveTheme, Sizable as _, h_flex, v_flex};
use moorline_api::model::{Host, ProxySpec};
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
            (None, None) => {
                empty_state(t!("import.intro").into_owned(), None, cx).into_any_element()
            }
        };
        self.wire_actions(root, cx)
            .child(header(t!("import.title").into_owned(), cx))
            .child(
                h_flex()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(div().flex_1().child(Input::new(&self.path_input).small()))
                    .child(
                        Button::new("import-browse")
                            .small()
                            .ghost()
                            .label(t!("keys.browse").into_owned())
                            .on_click(cx.listener(|this, _, window, cx| this.browse(window, cx))),
                    )
                    .child(
                        Button::new("import-preview")
                            .small()
                            .primary()
                            .loading(self.busy && self.choice.is_none())
                            .label(t!("import.preview").into_owned())
                            .on_click(cx.listener(|this, _, _, cx| this.preview(cx))),
                    ),
            )
            .children(render_notice(&self.notice, cx))
            .child(body)
    }
}

impl ImportWizard {
    fn render_preview(&self, choice: &ImportChoice, cx: &mut Context<Self>) -> AnyElement {
        let hosts = (choice.preview.hosts.iter().enumerate())
            .map(|(index, host)| self.render_host(choice, index, host, cx))
            .collect::<Vec<_>>();
        let hosts_section = section(t!("import.hosts").into_owned(), cx).children(hosts);
        v_flex()
            .flex_1()
            .min_h_0()
            .child(
                v_flex()
                    .id("import-preview-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .gap_4()
                    .p_3()
                    .child(hosts_section)
                    .children(self.render_key_files(choice, cx))
                    .children(render_warnings(choice, cx)),
            )
            .child(self.render_footer(choice, cx))
            .into_any_element()
    }

    /// The key files `IdentityFile` names, each with a checkbox.
    fn render_key_files(&self, choice: &ImportChoice, cx: &mut Context<Self>) -> Option<Div> {
        if choice.preview.key_files.is_empty() {
            return None;
        }
        let boxes: Vec<Checkbox> = (choice.preview.key_files.iter().enumerate())
            .map(|(index, path)| {
                Checkbox::new(element_id("import-key", index))
                    .checked(choice.key_files.contains(&index))
                    .label(path.clone())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(choice) = this.choice.as_mut() {
                            choice.toggle_key_file(index);
                            cx.notify();
                        }
                    }))
            })
            .collect();
        Some(section(t!("import.key_files").into_owned(), cx).children(boxes))
    }

    fn render_footer(&self, choice: &ImportChoice, cx: &mut Context<Self>) -> impl IntoElement {
        let hosts = choice.hosts_to_save().0.len();
        let keys = choice.key_files.len();
        h_flex()
            .gap_2()
            .px_3()
            .py_2()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(
                small_button(
                    "import-submit",
                    t!("import.submit", hosts = hosts, keys = keys).into_owned(),
                )
                .primary()
                .loading(self.busy)
                .on_click(cx.listener(|this, _, _, cx| this.import(cx))),
            )
            .child(
                small_button("import-close", t!("common.close").into_owned())
                    .ghost()
                    .on_click(cx.listener(|this, _, _, cx| this.close(cx))),
            )
    }

    fn render_host(
        &self,
        choice: &ImportChoice,
        index: usize,
        host: &Host,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut details = vec![format!("{}@{}:{}", host.username, host.address, host.port)];
        let jumps: Vec<&str> = host
            .jump_hosts
            .iter()
            .filter_map(|id| choice.preview.hosts.iter().find(|h| h.id == *id))
            .map(|h| h.label.as_str())
            .collect();
        if !jumps.is_empty() {
            details.push(t!("import.via", hosts = jumps.join(" → ")).into_owned());
        }
        if let Some(ProxySpec::Command { command }) = &host.proxy {
            // Runs on this machine at every connect: shown before it is saved.
            details.push(t!("import.proxy_command", command = command).into_owned());
        }
        if choice.duplicates.contains_key(&index) {
            details.push(t!("import.already_saved").into_owned());
        }
        v_flex()
            .gap_1()
            .child(
                Checkbox::new(element_id("import-host", index))
                    .checked(choice.hosts.contains(&index))
                    .label(host.label.clone())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(choice) = this.choice.as_mut() {
                            choice.toggle_host(index);
                            cx.notify();
                        }
                    })),
            )
            .child(muted(details.join(" · "), cx).text_xs().pl_6())
            .into_any_element()
    }

    fn render_done(&self, hosts: usize, keys: usize, cx: &mut Context<Self>) -> AnyElement {
        let finish = Button::new("import-done")
            .small()
            .primary()
            .label(t!("import.done_button").into_owned())
            .on_click(cx.listener(|this, _, _, cx| this.close(cx)));
        empty_state(
            t!("import.done", hosts = hosts, keys = keys).into_owned(),
            Some(finish.into_any_element()),
            cx,
        )
        .into_any_element()
    }
}

/// What the config holds that Moorline does not import (`Match` and the like).
fn render_warnings(choice: &ImportChoice, cx: &mut Context<ImportWizard>) -> Option<Div> {
    if choice.preview.warnings.is_empty() {
        return None;
    }
    let lines: Vec<Div> = (choice.preview.warnings.iter())
        .map(|warning| muted(warning.clone(), cx).text_xs())
        .collect();
    Some(section(t!("import.warnings").into_owned(), cx).children(lines))
}
