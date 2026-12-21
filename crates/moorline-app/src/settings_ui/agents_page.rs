use super::{
    NumberField, RulesEditor, SensitivePaths, TokenView, local_access_choices, mode_choices,
    set_default_mode, set_flag, set_local_access, setting, switch_setting, weakening,
};
use crate::hosts::HostDirectory;
use crate::prefs::Prefs;
use crate::workspace::OpenJournal;
use gpui::{App, AppContext as _, Context, Div, Entity, ParentElement as _, Window};
use moorline_api::agent::AgentSettings;
use moorline_ui_panels::look::{Section, segments, text_button};
use rust_i18n::t;

/// How long a request may wait for an answer, in seconds, and the step of the field.
const TIMEOUTS: std::ops::RangeInclusive<u32> = 10..=600;
const TIMEOUT_STEP: u32 = 5;
/// Where the rules stand among the sections: "Agent settings" opens the page there.
pub const RULES_SECTION: usize = 1;

/// The parts of the agents page that hold a state of their own.
pub struct AgentsParts {
    pub rules: Entity<RulesEditor>,
    paths: Entity<SensitivePaths>,
    token: Entity<TokenView>,
    timeout: Entity<NumberField>,
}

impl AgentsParts {
    /// The parts; `directory` names hosts and groups in rules.
    pub fn new<V: 'static>(
        directory: Entity<HostDirectory>,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> Self {
        Self {
            rules: cx.new(|cx| RulesEditor::new(directory, window, cx)),
            paths: cx.new(|cx| SensitivePaths::new(window, cx)),
            token: cx.new(|_| TokenView::new()),
            timeout: cx.new(|cx| NumberField::new(TIMEOUTS, TIMEOUT_STEP, set_timeout, window, cx)),
        }
    }

    /// Shows the stored timeout.
    pub fn sync(&self, window: &mut Window, cx: &mut App) {
        if let Some(secs) = Prefs::agent(cx).map(|agent| agent.approval_timeout_secs) {
            self.timeout
                .update(cx, |field, cx| field.show(secs, window, cx));
        }
    }

    /// What agents may do without asking, the rules, the paths that always ask, the bridge token
    /// and the way to the journal.
    pub fn sections(&self, agent: &AgentSettings, cx: &App) -> Vec<Section> {
        vec![
            self.permissions(agent, cx),
            Section::new(t!("settings.rules").into_owned()).child(self.rules.clone()),
            Section::new(t!("settings.sensitive_paths").into_owned()).child(self.paths.clone()),
            Section::new(t!("settings.token").into_owned()).child(self.token.clone()),
            journal(cx),
        ]
    }

    fn permissions(&self, agent: &AgentSettings, cx: &App) -> Section {
        let mode = segments(
            "default-mode",
            mode_choices(),
            agent.default_mode,
            |mode, _, cx| set_default_mode(mode, cx),
        );
        let local = segments(
            "local-access",
            local_access_choices(),
            agent.local_access,
            |mode, _, cx| set_local_access(mode, cx),
        );
        Section::new(t!("settings.permissions").into_owned())
            .child(setting(
                t!("settings.default_mode").into_owned(),
                mode,
                Some(t!("settings.default_mode_hint").into_owned()),
                cx,
            ))
            .child(setting(
                t!("settings.local_access").into_owned(),
                local,
                Some(t!("settings.local_access_hint").into_owned()),
                cx,
            ))
            .child(dangerous_switch(agent, cx))
            .child(signatures_switch(agent, cx))
            .child(setting(
                t!("settings.approval_timeout").into_owned(),
                self.timeout.clone(),
                Some(t!("settings.approval_timeout_hint").into_owned()),
                cx,
            ))
    }
}

/// Dangerous actions ask even in "no questions"; turning that off asks first.
fn dangerous_switch(agent: &AgentSettings, cx: &App) -> Div {
    switch_setting(
        "dangerous-asks",
        t!("settings.dangerous_in_bypass").into_owned(),
        agent.dangerous_asks_in_bypass,
        Some(t!("settings.dangerous_in_bypass_hint").into_owned()),
        |on, _, cx| {
            let confirm = weakening(t!("settings.dangerous_off_title").into_owned(), !on);
            set_flag(cx, "dangerous_asks_in_bypass", on, confirm, |agent, on| {
                agent.dangerous_asks_in_bypass = on;
            });
        },
        cx,
    )
}

/// Every signature through a forwarded agent asks; turning that off asks first.
fn signatures_switch(agent: &AgentSettings, cx: &App) -> Div {
    switch_setting(
        "confirm-signatures",
        t!("settings.confirm_signatures").into_owned(),
        agent.confirm_all_agent_signatures,
        Some(t!("settings.confirm_signatures_hint").into_owned()),
        |on, _, cx| {
            let confirm = weakening(t!("settings.signatures_off_title").into_owned(), !on);
            let name = "confirm_all_agent_signatures";
            set_flag(cx, name, on, confirm, |agent, on| {
                agent.confirm_all_agent_signatures = on;
            });
        },
        cx,
    )
}

fn set_timeout(secs: u32, cx: &mut App) {
    let Some(before) = Prefs::agent(cx).map(|agent| agent.approval_timeout_secs) else {
        return;
    };
    let what = format!("approval_timeout_secs: {before} -> {secs}");
    Prefs::update_agent(cx, what, move |agent| agent.approval_timeout_secs = secs);
}

/// The journal is a page of its own in the left column; here is only the way there.
fn journal(cx: &App) -> Section {
    let open = text_button("settings-journal", t!("settings.audit_open").into_owned())
        .on_click(|_, window, cx| window.dispatch_action(Box::new(OpenJournal), cx));
    let hint = super::hint_text(t!("settings.audit_hint").into_owned(), cx);
    Section::new(t!("settings.audit").into_owned())
        .child(gpui_component::h_flex().child(open))
        .child(hint)
}
