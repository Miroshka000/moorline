//! The host editor's "AI agents" section: the agent mode (Bypass only after a question) and
//! agent forwarding.

use super::render::on_take;
use super::view::HostEditor;
use crate::common::{confirm_row, muted};
use crate::look::{Section, segments};
use gpui::prelude::FluentBuilder as _;
use gpui::{Context, Div, ParentElement, Styled};
use gpui_component::h_flex;
use gpui_component::switch::Switch;
use moorline_api::agent::AgentMode;
use rust_i18n::t;

const MODES: [AgentMode; 5] = [
    AgentMode::Hidden,
    AgentMode::ReadOnly,
    AgentMode::Ask,
    AgentMode::AutoEdits,
    AgentMode::Bypass,
];

impl HostEditor {
    pub(super) fn render_agent(&self, cx: &mut Context<Self>) -> Section {
        let mode = self.inputs.agent_mode;
        let modes = segments(
            "agent-mode",
            MODES.map(|mode| (mode, mode_label(mode))),
            mode,
            on_take(cx, |this, mode, cx| this.choose_mode(mode, false, cx)),
        );
        let forwarding = Switch::new("agent-forwarding")
            .checked(self.inputs.agent_forwarding)
            .label(t!("hosts.agent_forwarding").into_owned())
            .on_click(cx.listener(|this, checked: &bool, _, cx| {
                this.inputs.agent_forwarding = *checked;
                cx.notify();
            }));
        Section::new(t!("hosts.section_agent").into_owned())
            .child(h_flex().child(modes))
            .child(muted(mode_description(mode), cx).text_xs())
            .when(self.confirm_bypass, |this| {
                this.child(self.render_bypass_question(cx))
            })
            .child(forwarding)
            .child(muted(t!("hosts.agent_forwarding_hint").into_owned(), cx).text_xs())
    }

    /// "Without questions" is switched on only with this explicit answer.
    fn render_bypass_question(&self, cx: &mut Context<Self>) -> Div {
        confirm_row(
            "bypass",
            t!("hosts.bypass_question").into_owned(),
            t!("hosts.bypass_confirm").into_owned(),
            cx.listener(|this, _, _, cx| this.choose_mode(AgentMode::Bypass, true, cx)),
            cx.listener(|this, _, _, cx| {
                this.confirm_bypass = false;
                cx.notify();
            }),
        )
    }
}

/// The short names the whole app uses for the modes (ARCHITECTURE §5).
fn mode_label(mode: AgentMode) -> String {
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
