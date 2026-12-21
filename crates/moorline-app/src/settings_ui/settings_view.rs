use super::{
    AgentsParts, LookFields, MasterPasswordView, RULES_SECTION, RulesEditor, SettingsPage,
    TransferFields, hint_text,
};
use crate::hosts::HostDirectory;
use crate::prefs::Prefs;
use crate::services::Services;
use crate::workspace::LockVault;
use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, Render, ScrollHandle, StatefulInteractiveElement as _, Styled, Window,
    container_query, div, point, px,
};
use gpui_component::{ActiveTheme as _, h_flex, v_flex};
use moorline_ui_panels::look::{
    ROOM_FOR_TITLES, Section, SwitchNames, page_bar, soft_scroll, text_button, unfold,
};
use rust_i18n::t;

/// The settings tab: the names of its pages in the bar, and the chosen page.
pub struct SettingsView {
    page: SettingsPage,
    look: LookFields,
    transfers: TransferFields,
    agents: AgentsParts,
    master: Entity<MasterPasswordView>,
    scroll: ScrollHandle,
    focus: FocusHandle,
}

impl Focusable for SettingsView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl SettingsView {
    /// The settings tab; `directory` names hosts and groups in rules.
    pub fn new(
        directory: Entity<HostDirectory>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            page: SettingsPage::Look,
            look: LookFields::new(window, cx),
            transfers: TransferFields::new(window, cx),
            agents: AgentsParts::new(directory, window, cx),
            master: cx.new(|cx| MasterPasswordView::new(window, cx)),
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
        }
    }

    /// The rules editor of Settings → Agents.
    pub fn rules(&self) -> &Entity<RulesEditor> {
        &self.agents.rules
    }

    /// Shows the agents page at the rules (from "Agent settings").
    pub fn reveal_rules(&mut self, cx: &mut Context<Self>) {
        self.page = SettingsPage::Agents;
        self.scroll.scroll_to_item(RULES_SECTION);
        cx.notify();
    }

    fn open(&mut self, page: SettingsPage, cx: &mut Context<Self>) {
        self.page = page;
        self.scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
    }

    /// The agents page needs their settings, which are in the vault.
    fn shown(&self, cx: &App) -> SettingsPage {
        match self.page {
            SettingsPage::Agents if Prefs::agent(cx).is_none() => SettingsPage::Look,
            page => page,
        }
    }

    fn render_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let shown = self.shown(cx);
        let unlocked = Prefs::agent(cx).is_some();
        let pages = SettingsPage::ALL
            .into_iter()
            .filter(|page| unlocked || *page != SettingsPage::Agents);
        let names = pages.fold(SwitchNames::new(cx), |names, page| {
            let open = cx.listener(move |this, _, _, cx| this.open(page, cx));
            names.name(page.key(), page.title(), page == shown, cx, move |name| {
                name.debug_selector(move || page.key().to_owned())
                    .on_click(open)
            })
        });
        // The words of the first name stand over the titles of the page.
        page_bar(cx).pl_0p5().child(names.finish())
    }

    fn render_page(&self, wide: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let sections = match (self.shown(cx), Prefs::agent(cx)) {
            (SettingsPage::Transfers, _) => self.transfers.sections(cx),
            (SettingsPage::Agents, Some(agent)) => self.agents.sections(agent, cx),
            (SettingsPage::Vault, _) => self.vault_sections(cx),
            (SettingsPage::Look | SettingsPage::Agents, _) => {
                let problems = Services::global(cx).core.tui_profiles.problems();
                self.look.sections(problems, cx)
            }
        };
        let sections = sections
            .into_iter()
            .map(|section| section.lay_out(wide, cx));
        soft_scroll(div().id("settings-page").size_full().children(sections)).track(&self.scroll)
    }

    fn vault_sections(&self, cx: &App) -> Vec<Section> {
        let lock = text_button("vault-lock", t!("vault.lock").into_owned())
            .on_click(|_, window, cx| window.dispatch_action(Box::new(LockVault), cx));
        let lock = Section::new(t!("vault.lock_title").into_owned())
            .child(h_flex().child(lock))
            .child(hint_text(t!("vault.lock_hint").into_owned(), cx));
        let change = Section::new(t!("vault.change_title").into_owned());
        vec![lock, change.child(self.master.clone())]
    }
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.look.sync(window, cx);
        self.transfers.sync(window, cx);
        self.agents.sync(window, cx);
        let error = Prefs::global(cx).last_error.clone().map(|error| {
            div()
                .px_3()
                .py_1p5()
                .text_sm()
                .text_color(cx.theme().danger)
                .child(t!("settings.save_failed", error = error).into_owned())
        });
        let view = cx.entity();
        let page = container_query(move |size, _, cx| {
            let wide = size.width >= ROOM_FOR_TITLES;
            view.update(cx, |view, cx| view.render_page(wide, cx))
        });
        let theme = cx.theme();
        v_flex()
            .track_focus(&self.focus)
            .size_full()
            .bg(theme.background)
            .child(self.render_bar(cx))
            .child(unfold("error", error))
            .child(div().flex_1().min_h_0().w_full().child(page))
    }
}
