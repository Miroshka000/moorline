//! Drawing the host editor: one scrolling form in sections.

use super::form::HostProblem;
use super::jumps::JumpProblem;
use super::proxy::{ProxyProblem, ProxyType};
use super::view::{HostEditor, HostEditorEvent};
use crate::common::{field, header, muted, render_notice, section};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::button::{Button, ButtonGroup, ButtonVariants as _};
use gpui_component::input::{Input, Textarea};
use gpui_component::select::Select;
use gpui_component::switch::Switch;
use gpui_component::{
    ActiveTheme, Disableable as _, Selectable as _, Sizable as _, h_flex, v_flex,
};
use moorline_api::agent::AgentMode;
use moorline_api::model::MAX_JUMP_DEPTH;
use rust_i18n::t;

/// The form does not grow wider than this: long lines are hard to read.
const FORM_MAX_WIDTH: f32 = 680.;
const MODES: [AgentMode; 5] = [
    AgentMode::Hidden,
    AgentMode::ReadOnly,
    AgentMode::Ask,
    AgentMode::AutoEdits,
    AgentMode::Bypass,
];

impl Render for HostEditor {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let root = v_flex()
            .id("host-editor")
            .size_full()
            .bg(cx.theme().background);
        let title = match &self.base {
            Some(host) if !self.is_new => t!("hosts.edit_title", host = host.label).into_owned(),
            _ => t!("hosts.new_title").into_owned(),
        };
        let form = v_flex()
            .w_full()
            .max_w(px(FORM_MAX_WIDTH))
            .gap_5()
            .p_4()
            .child(self.render_main(cx))
            .child(self.render_login(cx))
            .child(self.render_jumps(cx))
            .child(self.render_proxy(cx))
            .child(self.render_connection(cx))
            .child(self.render_agent(cx))
            .child(self.render_look(cx))
            .children(self.render_delete(cx));
        self.wire_actions(root, cx)
            .child(
                header(title, cx)
                    .child(
                        Button::new("host-save")
                            .small()
                            .primary()
                            .loading(self.saving)
                            .label(t!("common.save").into_owned())
                            .tooltip(t!("common.save_hint").into_owned())
                            .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
                    )
                    .child(
                        Button::new("host-close")
                            .small()
                            .ghost()
                            .label(t!("common.close").into_owned())
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(HostEditorEvent::Closed))),
                    ),
            )
            .children(render_notice(&self.notice, cx))
            .child(
                div()
                    .id("host-form")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(form),
            )
    }
}

impl HostEditor {
    /// The message for the first problem `pick` recognises.
    fn problem(&self, pick: impl Fn(&HostProblem) -> Option<String>) -> Option<SharedString> {
        self.problems.iter().find_map(pick).map(SharedString::from)
    }

    fn render_main(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let inputs = &self.inputs;
        let address_error = self.problem(|p| match p {
            HostProblem::AddressMissing => Some(t!("hosts.address_missing").into_owned()),
            HostProblem::AddressHasSpaces => Some(t!("hosts.address_spaces").into_owned()),
            _ => None,
        });
        let port_error = self
            .problem(|p| matches!(p, HostProblem::Port).then(|| t!("hosts.bad_port").into_owned()));
        let user_error = self.problem(|p| {
            matches!(p, HostProblem::UserMissing).then(|| t!("hosts.user_missing").into_owned())
        });
        section(t!("hosts.section_main").into_owned(), cx)
            .child(field(
                t!("hosts.label").into_owned(),
                Input::new(&inputs.label).small(),
                None,
                cx,
            ))
            .child(
                h_flex()
                    .gap_3()
                    .items_start()
                    .child(div().flex_1().child(field(
                        t!("hosts.address").into_owned(),
                        Input::new(&inputs.address).small(),
                        address_error,
                        cx,
                    )))
                    .child(div().w(px(100.)).child(field(
                        t!("hosts.port").into_owned(),
                        Input::new(&inputs.port).small(),
                        port_error,
                        cx,
                    ))),
            )
            .child(field(
                t!("hosts.username").into_owned(),
                Input::new(&inputs.username).small(),
                user_error,
                cx,
            ))
            .child(
                h_flex()
                    .gap_3()
                    .items_start()
                    .child(div().flex_1().child(field(
                        t!("hosts.group").into_owned(),
                        Select::new(&inputs.group).small(),
                        None,
                        cx,
                    )))
                    .child(div().flex_1().child(field(
                        t!("hosts.tags").into_owned(),
                        Input::new(&inputs.tags).small(),
                        None,
                        cx,
                    ))),
            )
    }

    fn render_login(&self, cx: &mut Context<Self>) -> impl IntoElement {
        section(t!("hosts.section_login").into_owned(), cx)
            .child(field(
                t!("hosts.identity").into_owned(),
                Select::new(&self.inputs.identity).small(),
                None,
                cx,
            ))
            .child(muted(t!("hosts.identity_hint").into_owned(), cx).text_xs())
    }

    fn render_jumps(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let error = self.problem(|p| match p {
            HostProblem::Jump(JumpProblem::Cycle(id)) => {
                Some(t!("hosts.jump_cycle", host = self.host_label(*id)).into_owned())
            }
            HostProblem::Jump(JumpProblem::TooDeep) => {
                Some(t!("hosts.jump_too_deep", max = MAX_JUMP_DEPTH).into_owned())
            }
            HostProblem::Jump(JumpProblem::Missing(_)) => {
                Some(t!("hosts.jump_missing").into_owned())
            }
            _ => None,
        });
        let count = self.inputs.jump_hosts.len();
        let rows: Vec<AnyElement> = self
            .inputs
            .jump_hosts
            .iter()
            .enumerate()
            .map(|(index, id)| {
                let small = |name: &str, label: &str| {
                    Button::new(SharedString::from(format!("jump-{name}-{index}")))
                        .xsmall()
                        .ghost()
                        .label(label.to_owned())
                };
                h_flex()
                    .gap_2()
                    .child(muted(format!("{}.", index + 1), cx).w(px(20.)))
                    .child(div().flex_1().text_sm().child(self.host_label(*id)))
                    .child(small("up", "↑").disabled(index == 0).on_click(
                        cx.listener(move |this, _, _, cx| this.move_jump(index, true, cx)),
                    ))
                    .child(small("down", "↓").disabled(index + 1 == count).on_click(
                        cx.listener(move |this, _, _, cx| this.move_jump(index, false, cx)),
                    ))
                    .child(small("remove", &t!("hosts.jump_remove")).on_click(
                        cx.listener(move |this, _, window, cx| this.remove_jump(index, window, cx)),
                    ))
                    .into_any_element()
            })
            .collect();
        section(t!("hosts.section_jumps").into_owned(), cx)
            .when(rows.is_empty(), |this| {
                this.child(muted(t!("hosts.no_jumps").into_owned(), cx))
            })
            .children(rows)
            .child(field(
                t!("hosts.jump_add").into_owned(),
                Select::new(&self.inputs.jump_add).small(),
                error,
                cx,
            ))
    }

    fn render_proxy(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let inputs = &self.inputs;
        let kinds = ButtonGroup::new("proxy-kind")
            .small()
            .children(ProxyType::ALL.iter().map(|kind| {
                Button::new(SharedString::from(format!("proxy-{kind:?}")))
                    .label(proxy_label(*kind))
                    .selected(inputs.proxy_type == *kind)
            }))
            .on_click(cx.listener(|this, clicked: &Vec<usize>, _, cx| {
                if let Some(index) = clicked.first() {
                    this.set_proxy_type(ProxyType::ALL[*index], cx);
                }
            }));
        let proxy_error = |want: ProxyProblem, key: &str| {
            self.problem(|p| {
                matches!(p, HostProblem::Proxy(got) if *got == want).then(|| t!(key).into_owned())
            })
        };
        section(t!("hosts.section_proxy").into_owned(), cx)
            .child(kinds)
            .when(inputs.proxy_type.is_server(), |this| {
                this.child(
                    h_flex()
                        .gap_3()
                        .items_start()
                        .child(div().flex_1().child(field(
                            t!("hosts.proxy_address").into_owned(),
                            Input::new(&inputs.proxy_address).small(),
                            proxy_error(ProxyProblem::AddressMissing, "hosts.address_missing"),
                            cx,
                        )))
                        .child(div().w(px(100.)).child(field(
                            t!("hosts.port").into_owned(),
                            Input::new(&inputs.proxy_port).small(),
                            proxy_error(ProxyProblem::Port, "hosts.bad_port"),
                            cx,
                        ))),
                )
                .child(field(
                    t!("hosts.proxy_username").into_owned(),
                    Input::new(&inputs.proxy_username).small(),
                    None,
                    cx,
                ))
                .child(
                    h_flex()
                        .gap_3()
                        .items_start()
                        .child(div().flex_1().child(field(
                            t!("hosts.proxy_password").into_owned(),
                            Select::new(&inputs.proxy_identity).small(),
                            None,
                            cx,
                        )))
                        .child(div().flex_1().child(field(
                            t!("hosts.proxy_new_password").into_owned(),
                            Input::new(&inputs.proxy_password).small(),
                            None,
                            cx,
                        ))),
                )
                .child(muted(t!("hosts.proxy_password_hint").into_owned(), cx).text_xs())
            })
            .when(inputs.proxy_type == ProxyType::Command, |this| {
                this.child(field(
                    t!("hosts.proxy_command").into_owned(),
                    Input::new(&inputs.proxy_command).small(),
                    proxy_error(ProxyProblem::CommandMissing, "hosts.command_missing"),
                    cx,
                ))
                .child(muted(t!("hosts.proxy_command_hint").into_owned(), cx).text_xs())
            })
    }

    fn render_connection(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let inputs = &self.inputs;
        let keepalive_error = self.problem(|p| {
            matches!(p, HostProblem::Keepalive).then(|| t!("hosts.bad_keepalive").into_owned())
        });
        let env_error = self.problem(|p| match p {
            HostProblem::EnvLine(line) => Some(t!("hosts.bad_env", line = line).into_owned()),
            _ => None,
        });
        section(t!("hosts.section_connection").into_owned(), cx)
            .child(div().w(px(200.)).child(field(
                t!("hosts.keepalive").into_owned(),
                Input::new(&inputs.keepalive).small(),
                keepalive_error,
                cx,
            )))
            .child(field(
                t!("hosts.env").into_owned(),
                Textarea::new(&inputs.env),
                env_error,
                cx,
            ))
            .child(field(
                t!("hosts.startup_command").into_owned(),
                Input::new(&inputs.startup_command).small(),
                None,
                cx,
            ))
    }

    fn render_agent(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mode = self.inputs.agent_mode;
        let modes = ButtonGroup::new("agent-mode")
            .small()
            .children(MODES.iter().map(|m| {
                Button::new(SharedString::from(format!("agent-mode-{m:?}")))
                    .label(mode_label(*m))
                    .selected(mode == *m)
            }))
            .on_click(cx.listener(|this, clicked: &Vec<usize>, _, cx| {
                if let Some(index) = clicked.first() {
                    this.choose_mode(MODES[*index], false, cx);
                }
            }));
        section(t!("hosts.section_agent").into_owned(), cx)
            .child(modes)
            .child(muted(mode_description(mode), cx).text_xs())
            .when(self.confirm_bypass, |this| {
                this.child(
                    h_flex()
                        .gap_2()
                        .child(
                            div()
                                .flex_1()
                                .text_sm()
                                .text_color(cx.theme().danger)
                                .child(t!("hosts.bypass_question").into_owned()),
                        )
                        .child(
                            Button::new("bypass-yes")
                                .small()
                                .danger()
                                .label(t!("hosts.bypass_confirm").into_owned())
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.choose_mode(AgentMode::Bypass, true, cx)
                                })),
                        )
                        .child(
                            Button::new("bypass-no")
                                .small()
                                .ghost()
                                .label(t!("common.cancel").into_owned())
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.confirm_bypass = false;
                                    cx.notify();
                                })),
                        ),
                )
            })
            .child(
                Switch::new("agent-forwarding")
                    .checked(self.inputs.agent_forwarding)
                    .label(t!("hosts.agent_forwarding").into_owned())
                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                        this.inputs.agent_forwarding = *checked;
                        cx.notify();
                    })),
            )
            .child(muted(t!("hosts.agent_forwarding_hint").into_owned(), cx).text_xs())
    }

    fn render_look(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let color_error = self.problem(|p| {
            matches!(p, HostProblem::Color).then(|| t!("hosts.bad_color").into_owned())
        });
        section(t!("hosts.section_look").into_owned(), cx)
            .child(div().w(px(200.)).child(field(
                t!("hosts.color").into_owned(),
                Input::new(&self.inputs.color).small(),
                color_error,
                cx,
            )))
            .child(field(
                t!("hosts.notes").into_owned(),
                Textarea::new(&self.inputs.notes),
                None,
                cx,
            ))
    }

    fn render_delete(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        if self.is_new || self.base.is_none() {
            return None;
        }
        Some(
            h_flex()
                .gap_2()
                .pt_4()
                .border_t_1()
                .border_color(cx.theme().border)
                .map(|this| {
                    if self.confirm_delete {
                        this.child(
                            div()
                                .flex_1()
                                .text_sm()
                                .child(t!("hosts.confirm_delete").into_owned()),
                        )
                        .child(
                            Button::new("host-delete-yes")
                                .small()
                                .danger()
                                .label(t!("common.delete").into_owned())
                                .on_click(cx.listener(|this, _, _, cx| this.delete(cx))),
                        )
                        .child(
                            Button::new("host-delete-no")
                                .small()
                                .ghost()
                                .label(t!("common.cancel").into_owned())
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.confirm_delete = false;
                                    cx.notify();
                                })),
                        )
                    } else {
                        this.child(
                            Button::new("host-delete")
                                .small()
                                .ghost()
                                .label(t!("hosts.delete").into_owned())
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.confirm_delete = true;
                                    cx.notify();
                                })),
                        )
                    }
                }),
        )
    }
}

fn proxy_label(kind: ProxyType) -> String {
    match kind {
        ProxyType::None => t!("hosts.proxy_none"),
        ProxyType::Socks5 => t!("hosts.proxy_socks5"),
        ProxyType::Http => t!("hosts.proxy_http"),
        ProxyType::Command => t!("hosts.proxy_command_kind"),
    }
    .into_owned()
}

/// The short names the whole app uses for the modes (ARCHITECTURE §5).
pub(crate) fn mode_label(mode: AgentMode) -> String {
    match mode {
        AgentMode::Hidden => t!("modes.hidden"),
        AgentMode::ReadOnly => t!("modes.read_only"),
        AgentMode::Ask => t!("modes.ask"),
        AgentMode::AutoEdits => t!("modes.auto_edits"),
        AgentMode::Bypass => t!("modes.bypass"),
    }
    .into_owned()
}

fn mode_description(mode: AgentMode) -> String {
    match mode {
        AgentMode::Hidden => t!("modes.hidden_text"),
        AgentMode::ReadOnly => t!("modes.read_only_text"),
        AgentMode::Ask => t!("modes.ask_text"),
        AgentMode::AutoEdits => t!("modes.auto_edits_text"),
        AgentMode::Bypass => t!("modes.bypass_text"),
    }
    .into_owned()
}
