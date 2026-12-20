//! The host editor's "AI agents" section: the agent mode (Bypass only after a question) and
//! agent forwarding.

use super::view::HostEditor;
use crate::common::{confirm_row, element_id, muted, section};
use gpui::prelude::FluentBuilder as _;
use gpui::{Context, Div, IntoElement, ParentElement, Styled};
use gpui_component::button::{Button, ButtonGroup};
use gpui_component::switch::Switch;
use gpui_component::{Selectable as _, Sizable as _};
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
    pub(super) fn render_agent(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mode = self.inputs.agent_mode;
        let modes = ButtonGroup::new("agent-mode")
            .small()
            .children(MODES.iter().map(|option| {
                Button::new(element_id("agent-mode", format!("{option:?}")))
                    .label(mode_label(*option))
                    .selected(mode == *option)
            }))
            .on_click(cx.listener(|this, clicked: &Vec<usize>, _, cx| {
                if let Some(index) = clicked.first() {
                    this.choose_mode(MODES[*index], false, cx);
                }
            }));
        let forwarding = Switch::new("agent-forwarding")
            .checked(self.inputs.agent_forwarding)
            .label(t!("hosts.agent_forwarding").into_owned())
            .on_click(cx.listener(|this, checked: &bool, _, cx| {
                this.inputs.agent_forwarding = *checked;
                cx.notify();
            }));
        section(t!("hosts.section_agent").into_owned(), cx)
            .child(modes)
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
