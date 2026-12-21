use super::{
    AgentsParts, AppearanceFields, AuditView, RULES_ITEM_ID, RulesEditor, SensitivePaths,
    TokenView, VaultView, agents_page, appearance_page, transfers_page,
};
use crate::hosts::HostDirectory;
use crate::prefs::Prefs;
use crate::services::Services;
use gpui::{
    AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, Styled, Window, div, prelude::FluentBuilder as _,
};
use gpui_component::setting::{SettingGroup, SettingItem, SettingPage, Settings, SettingsState};
use gpui_component::{ActiveTheme as _, v_flex};
use rust_i18n::t;

/// The settings tab: Appearance, Transfers, Agents (while the vault is open), Vault.
pub struct SettingsView {
    state: Entity<SettingsState>,
    appearance: AppearanceFields,
    agents: AgentsParts,
    vault: Entity<VaultView>,
    focus: FocusHandle,
}

impl Focusable for SettingsView {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl SettingsView {
    /// The settings tab; `directory` names hosts and groups in rules and the journal.
    pub fn new(
        directory: Entity<HostDirectory>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let agents = AgentsParts {
            rules: cx.new(|cx| RulesEditor::new(directory.clone(), window, cx)),
            paths: cx.new(|cx| SensitivePaths::new(window, cx)),
            token: cx.new(|_| TokenView::new()),
            audit: cx.new(|cx| AuditView::new(directory, cx)),
        };
        Self {
            state: cx.new(|cx| SettingsState::new(window, cx)),
            appearance: AppearanceFields::new(window, cx),
            agents,
            vault: cx.new(|cx| VaultView::new(window, cx)),
            focus: cx.focus_handle(),
        }
    }

    /// The rules editor of Settings → Agents.
    pub fn rules(&self) -> &Entity<RulesEditor> {
        &self.agents.rules
    }

    /// Shows the agents page at the rules (from "Agent settings").
    pub fn reveal_rules(&mut self, cx: &mut Context<Self>) {
        self.state
            .update(cx, |state, cx| state.reveal_item(RULES_ITEM_ID, cx));
    }

    fn vault_page(&self) -> SettingPage {
        let vault = self.vault.clone();
        SettingPage::new(t!("settings.vault").into_owned())
            .group(SettingGroup::new().item(SettingItem::render(move |_, _, _| vault.clone())))
    }
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.appearance.sync(window, cx);
        let tui_problems = Services::global(cx).core.tui_profiles.problems();
        let mut pages = vec![
            appearance_page(&self.appearance, tui_problems),
            transfers_page(),
        ];
        let unlocked = Prefs::agent(cx).is_some();
        if unlocked {
            pages.push(agents_page(&self.agents));
        }
        pages.push(self.vault_page());
        let error = Prefs::global(cx).last_error.clone();
        let theme = cx.theme();
        v_flex()
            .track_focus(&self.focus)
            .size_full()
            .bg(theme.background)
            .when_some(error, |view, error| {
                view.child(
                    div()
                        .px_4()
                        .py_2()
                        .text_sm()
                        .text_color(theme.danger)
                        .child(t!("settings.save_failed", error = error).into_owned()),
                )
            })
            .child(
                Settings::new("moorline-settings")
                    .state(&self.state)
                    .sidebar_width(gpui::px(200.))
                    .pages(pages),
            )
    }
}
