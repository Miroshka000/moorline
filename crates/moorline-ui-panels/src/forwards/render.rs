//! Drawing the forwards panel.

use super::form::{ForwardField, ForwardType};
use super::rows::{ForwardRow, describe};
use super::view::{FormInputs, ForwardsPanel};
use crate::common::{empty_state, field, format, header, muted, render_notice};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    Render, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::button::{Button, ButtonGroup, ButtonVariants as _};
use gpui_component::input::{Input, InputState};
use gpui_component::select::Select;
use gpui_component::switch::Switch;
use gpui_component::{ActiveTheme, Selectable as _, Sizable as _, h_flex, v_flex};
use moorline_api::forward::ForwardState;
use rust_i18n::t;

impl Render for ForwardsPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = v_flex()
            .id("forwards-panel")
            .size_full()
            .bg(cx.theme().background);
        let title = match self.host {
            Some(host) => t!("forwards.title_host", host = self.host_label(host)).into_owned(),
            None => t!("forwards.title").into_owned(),
        };
        self.wire_actions(root, cx)
            .child(
                header(title, cx).child(
                    Button::new("forwards-new")
                        .small()
                        .primary()
                        .label(t!("forwards.new").into_owned())
                        .tooltip(t!("forwards.new_hint").into_owned())
                        .on_click(cx.listener(|this, _, window, cx| this.open_form(window, cx))),
                ),
            )
            .children(render_notice(&self.notice, cx))
            .children(self.render_form(cx))
            .child(self.render_list(cx))
    }
}

impl ForwardsPanel {
    fn render_list(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.rows.is_empty() {
            let add = Button::new("forwards-empty-new")
                .small()
                .primary()
                .label(t!("forwards.new").into_owned())
                .on_click(cx.listener(|this, _, window, cx| this.open_form(window, cx)));
            return empty_state(
                t!("forwards.empty").into_owned(),
                Some(add.into_any_element()),
                cx,
            )
            .into_any_element();
        }
        let rows: Vec<AnyElement> = self
            .rows
            .iter()
            .enumerate()
            .map(|(index, row)| self.render_row(index, row, cx))
            .collect();
        let list = div().id("forwards-list").flex_1().overflow_y_scroll();
        self.wire_list_actions(list, cx)
            .children(rows)
            .into_any_element()
    }

    fn render_row(&self, index: usize, row: &ForwardRow, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.cursor == Some(index);
        let title = row
            .spec
            .label
            .clone()
            .unwrap_or_else(|| describe(&row.spec.kind));
        let mut details = vec![self.host_label(row.host())];
        if row.spec.label.is_some() {
            details.push(describe(&row.spec.kind));
        }
        if let Some(live) = &row.live {
            details.push(t!("forwards.connections", count = live.active_connections).into_owned());
            details.push(format!(
                "↓ {} ↑ {}",
                format::bytes(live.bytes_in),
                format::bytes(live.bytes_out)
            ));
        }
        if let Some(client) = &row.spec.created_by {
            details.push(t!("forwards.by_agent", client = client).into_owned());
        }
        if let Some(expires) = row.spec.expires_at {
            details.push(t!("forwards.until", time = format::date(expires)).into_owned());
        }
        if row.spec.auto_start {
            details.push(t!("forwards.auto").into_owned());
        }
        h_flex()
            .id(SharedString::from(format!("forward-row-{index}")))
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
                            .child(title),
                    )
                    .child(muted(details.join(" · "), cx).text_xs().truncate()),
            )
            .child(state_label(row, cx))
            .child(self.render_row_actions(index, row, cx))
            .into_any_element()
    }

    fn render_row_actions(
        &self,
        index: usize,
        row: &ForwardRow,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let button = |name: &str, label: String| {
            Button::new(SharedString::from(format!("forward-{name}-{index}")))
                .small()
                .label(label)
        };
        let confirm = row.saved.is_some() && self.confirm_delete == row.saved;
        let running = row.is_running();
        let live = row.live.as_ref().map(|live| live.id);
        let spec = row.spec.clone();
        let deleting = row.clone();
        h_flex()
            .gap_1()
            .when(confirm, |this| {
                let deleting = deleting.clone();
                this.child(muted(t!("forwards.confirm_delete").into_owned(), cx))
                    .child(
                        button("delete-yes", t!("common.delete").into_owned())
                            .danger()
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.delete(&deleting, cx)),
                            ),
                    )
                    .child(
                        button("delete-no", t!("common.cancel").into_owned())
                            .ghost()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.confirm_delete = None;
                                cx.notify();
                            })),
                    )
            })
            .when(!confirm, |this| {
                this.child(match (running, live) {
                    (true, Some(id)) => button("stop", t!("forwards.stop").into_owned())
                        .on_click(cx.listener(move |this, _, _, cx| this.stop(id, cx))),
                    _ => button("start", t!("forwards.start").into_owned())
                        .primary()
                        .on_click(cx.listener(move |this, _, _, cx| this.start(spec.clone(), cx))),
                })
                .when_some(row.saved, |this, id| {
                    this.child(
                        button("delete", t!("common.delete").into_owned())
                            .ghost()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.confirm_delete = Some(id);
                                cx.notify();
                            })),
                    )
                })
            })
    }

    fn render_form(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let form = self.form.as_ref()?;
        let error = |field: ForwardField, key: &str| {
            form.errors
                .contains(&field)
                .then(|| SharedString::from(t!(key).into_owned()))
        };
        let kinds = ButtonGroup::new("forward-kind")
            .small()
            .children(ForwardType::ALL.iter().map(|kind| {
                Button::new(SharedString::from(format!("forward-kind-{kind:?}")))
                    .label(kind_label(*kind))
                    .selected(form.kind == *kind)
            }))
            .on_click(cx.listener(|this, clicked: &Vec<usize>, _, cx| {
                if let (Some(form), Some(index)) = (this.form.as_mut(), clicked.first()) {
                    form.kind = ForwardType::ALL[*index];
                    cx.notify();
                }
            }));
        let needs_target = form.kind.needs_target();
        let small_input = |input: &Entity<InputState>| Input::new(input).small();
        Some(
            v_flex()
                .gap_3()
                .px_3()
                .py_3()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(
                    h_flex()
                        .gap_3()
                        .child(div().w(px(260.)).child(field(
                            t!("forwards.host").into_owned(),
                            Select::new(&form.host).small(),
                            error(ForwardField::Host, "forwards.host_missing"),
                            cx,
                        )))
                        .child(field(t!("forwards.kind").into_owned(), kinds, None, cx)),
                )
                .child(
                    h_flex()
                        .gap_3()
                        .items_start()
                        .child(div().flex_1().child(field(
                            t!("forwards.bind_addr").into_owned(),
                            small_input(&form.bind_addr),
                            error(ForwardField::BindAddr, "forwards.bad_address"),
                            cx,
                        )))
                        .child(div().w(px(110.)).child(field(
                            t!("forwards.bind_port").into_owned(),
                            small_input(&form.bind_port),
                            error(ForwardField::BindPort, "forwards.bad_port"),
                            cx,
                        )))
                        .when(needs_target, |this| {
                            this.child(div().flex_1().child(field(
                                t!("forwards.target_host").into_owned(),
                                small_input(&form.target_host),
                                error(ForwardField::TargetHost, "forwards.bad_address"),
                                cx,
                            )))
                            .child(div().w(px(110.)).child(field(
                                t!("forwards.target_port").into_owned(),
                                small_input(&form.target_port),
                                error(ForwardField::TargetPort, "forwards.bad_port"),
                                cx,
                            )))
                        }),
                )
                .child(field(
                    t!("forwards.label").into_owned(),
                    small_input(&form.label),
                    None,
                    cx,
                ))
                .child(self.render_form_switches(form, cx))
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            Button::new("forward-submit")
                                .small()
                                .primary()
                                .label(t!("forwards.submit").into_owned())
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.submit(window, cx)),
                                ),
                        )
                        .child(
                            Button::new("forward-cancel")
                                .small()
                                .ghost()
                                .label(t!("common.cancel").into_owned())
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.close_form(window, cx)),
                                ),
                        ),
                ),
        )
    }

    fn render_form_switches(&self, form: &FormInputs, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .gap_4()
            .child(
                Switch::new("forward-save")
                    .checked(form.save)
                    .label(t!("forwards.save").into_owned())
                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                        if let Some(form) = this.form.as_mut() {
                            form.save = *checked;
                            cx.notify();
                        }
                    })),
            )
            .when(form.save, |this| {
                this.child(
                    Switch::new("forward-auto-start")
                        .checked(form.auto_start)
                        .label(t!("forwards.auto_start").into_owned())
                        .on_click(cx.listener(|this, checked: &bool, _, cx| {
                            if let Some(form) = this.form.as_mut() {
                                form.auto_start = *checked;
                                cx.notify();
                            }
                        })),
                )
            })
    }
}

fn kind_label(kind: ForwardType) -> String {
    match kind {
        ForwardType::Local => t!("forwards.local").into_owned(),
        ForwardType::Remote => t!("forwards.remote").into_owned(),
        ForwardType::Dynamic => t!("forwards.dynamic").into_owned(),
    }
}

/// The state as one short word in its color: running green, failed red, the rest muted.
fn state_label(row: &ForwardRow, cx: &Context<ForwardsPanel>) -> impl IntoElement {
    let theme = cx.theme();
    let (text, color) = match row.live.as_ref().map(|live| &live.state) {
        Some(ForwardState::Listening { bound_port }) => (
            t!("forwards.listening", port = bound_port).into_owned(),
            theme.success,
        ),
        Some(ForwardState::Starting) => {
            (t!("forwards.starting").into_owned(), theme.muted_foreground)
        }
        Some(ForwardState::Failed { error }) => (
            t!("forwards.failed", error = error).into_owned(),
            theme.danger,
        ),
        Some(ForwardState::Stopped) | None => {
            (t!("forwards.stopped").into_owned(), theme.muted_foreground)
        }
    };
    div().flex_none().text_sm().text_color(color).child(text)
}
