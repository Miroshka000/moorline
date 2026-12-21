use super::{
    RuleDraft, action_label, add_rule, drop_rule, hint_text, row_box, rule_row, rule_summary,
};
use crate::hosts::{DirectoryChanged, HostDirectory};
use crate::prefs::Prefs;
use gpui::{
    AnyElement, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement, Render, Styled, Subscription, Window, div, prelude::FluentBuilder as _,
};
use gpui_component::input::{InputEvent, InputState};
use gpui_component::menu::DropdownMenu as _;
use gpui_component::{ActiveTheme as _, h_flex, v_flex};
use moorline_api::agent::{RuleAction, RuleScope};
use moorline_ui_panels::look::{code_field, text_button};
use rust_i18n::t;

/// Settings → Agents → Rules: the saved allow/ask/deny rules and a line to add one, written
/// like in Claude Code (`exec(systemctl status *)`, `fs_read(/etc/shadow)`).
pub struct RulesEditor {
    pub(super) directory: Entity<HostDirectory>,
    text: Entity<InputState>,
    pub(super) action: RuleAction,
    pub(super) scope: RuleScope,
    error: Option<String>,
    _subscriptions: Vec<Subscription>,
}

impl RulesEditor {
    /// The editor; `directory` names hosts and groups in scopes.
    pub fn new(
        directory: Entity<HostDirectory>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let text = cx.new(|cx| {
            InputState::new(window, cx).placeholder(t!("rules.placeholder").into_owned())
        });
        let subscriptions = vec![
            cx.subscribe(&directory, |_, _, _: &DirectoryChanged, cx| cx.notify()),
            cx.subscribe_in(&text, window, |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.add(window, cx);
                }
            }),
        ];
        Self {
            directory,
            text,
            action: RuleAction::Deny,
            scope: RuleScope::All,
            error: None,
            _subscriptions: subscriptions,
        }
    }

    /// Checks the typed rule and saves it at the end of the list.
    pub fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(existing) = Prefs::agent(cx).map(|agent| agent.rules.clone()) else {
            return;
        };
        let draft = RuleDraft {
            text: self.text.read(cx).value().to_string(),
            action: self.action,
            scope: self.scope.clone(),
        };
        match draft.check(&existing) {
            Ok(rule) => {
                self.error = None;
                self.text
                    .update(cx, |text, cx| text.set_value("", window, cx));
                let what = format!("add rule: {}", rule_summary(&rule));
                Prefs::update_agent(cx, what, move |agent| add_rule(&mut agent.rules, &rule));
            }
            Err(error) => self.error = Some(error.to_string()),
        }
        cx.notify();
    }

    /// Deletes the rule at `index` of the saved list.
    pub fn remove(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(rule) = Prefs::agent(cx).and_then(|agent| agent.rules.get(index).cloned()) else {
            return;
        };
        let what = format!("remove rule: {}", rule_summary(&rule));
        Prefs::update_agent(cx, what, move |agent| drop_rule(&mut agent.rules, &rule));
        cx.notify();
    }

    /// Why the last typed rule was refused.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// The add line: action, the rule as text (`rule-text` in tests), scope, "add" (`rule-add`).
    fn render_add_line(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let action_button = text_button("rule-action", action_label(self.action))
            .dropdown_caret()
            .dropdown_menu({
                let (editor, action) = (cx.weak_entity(), self.action);
                move |menu, _, _| super::action_menu(menu, action, &editor)
            });
        h_flex()
            .gap_2()
            .child(action_button)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .debug_selector(|| "rule-text".to_owned())
                    .child(code_field(&self.text, cx).w_full()),
            )
            .child(super::scope_button(self, cx))
            .child(
                text_button("rule-add", t!("rules.add").into_owned())
                    .debug_selector(|| "rule-add".to_owned())
                    .on_click(cx.listener(|this, _, window, cx| this.add(window, cx))),
            )
    }
}

impl Render for RulesEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rules = Prefs::agent(cx)
            .map(|a| a.rules.clone())
            .unwrap_or_default();
        let rows: Vec<AnyElement> = rules
            .iter()
            .enumerate()
            .map(|(index, rule)| rule_row(index, rule, &self.directory, cx))
            .collect();
        let danger = cx.theme().danger;
        v_flex()
            .w_full()
            .gap_2()
            .children(row_box(rows, cx))
            .child(self.render_add_line(cx))
            .when_some(self.error.clone(), |list, error| {
                list.child(div().text_sm().text_color(danger).child(error))
            })
            .child(hint_text(t!("rules.hint").into_owned(), cx))
    }
}
