use super::{
    RuleDraft, action_label, add_rule, drop_rule, rule_summary, scope_choices, scope_label,
};
use crate::approvals::escape_hidden;
use crate::hosts::{DirectoryChanged, HostDirectory};
use crate::prefs::Prefs;
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, IntoElement, ParentElement, Render,
    SharedString, Styled, Subscription, WeakEntity, Window, div, prelude::FluentBuilder as _,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use moorline_api::agent::{PermissionRule, RuleAction, RuleScope};
use rust_i18n::t;

/// Settings → Agents → Rules: the saved allow/ask/deny rules and a line to add one, written
/// like in Claude Code (`exec(systemctl status *)`, `fs_read(/etc/shadow)`).
pub struct RulesEditor {
    directory: Entity<HostDirectory>,
    text: Entity<InputState>,
    action: RuleAction,
    scope: RuleScope,
    error: Option<String>,
    _subscriptions: Vec<Subscription>,
}

impl RulesEditor {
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

    pub fn remove(&mut self, index: usize, cx: &mut Context<Self>) {
        let Some(rule) = Prefs::agent(cx).and_then(|agent| agent.rules.get(index).cloned()) else {
            return;
        };
        let what = format!("remove rule: {}", rule_summary(&rule));
        Prefs::update_agent(cx, what, move |agent| drop_rule(&mut agent.rules, &rule));
        cx.notify();
    }

    /// Fills the add line as if typed (scenario tests).
    #[cfg(test)]
    pub fn set_draft(
        &mut self,
        text: &str,
        action: RuleAction,
        scope: RuleScope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = text.to_owned();
        self.text
            .update(cx, |input, cx| input.set_value(text, window, cx));
        self.action = action;
        self.scope = scope;
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    fn render_rule(
        &self,
        index: usize,
        rule: &PermissionRule,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let directory = self.directory.read(cx);
        let scope = scope_label(&rule.scope, directory.hosts(), directory.groups());
        let action_color = match rule.action {
            RuleAction::Deny => theme.danger,
            RuleAction::Ask => theme.warning,
            RuleAction::Allow => theme.foreground,
        };
        let mut details = vec![scope];
        if let Some(client) = &rule.client {
            details.push(t!("rules.client", client = escape_hidden(client)).into_owned());
        }
        if let Some(until) = rule.expires_at {
            let until = until.format("%Y-%m-%d %H:%M UTC").to_string();
            details.push(t!("rules.until", time = until).into_owned());
        }
        h_flex()
            .gap_3()
            .py_1()
            .text_sm()
            .child(
                div()
                    .w_20()
                    .flex_none()
                    .text_color(action_color)
                    .child(action_label(rule.action)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .font_family(theme.mono_font_family.clone())
                    .child(escape_hidden(&rule.to_string())),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(details.join(" · ")),
            )
            .child(
                Button::new(("remove-rule", index))
                    .label(t!("rules.remove").into_owned())
                    .ghost()
                    .xsmall()
                    .on_click(cx.listener(move |this, _, _, cx| this.remove(index, cx))),
            )
            .into_any_element()
    }

    fn render_add_line(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let editor = cx.weak_entity();
        let action = self.action;
        let action_button = Button::new("rule-action")
            .label(action_label(action))
            .small()
            .dropdown_caret(true)
            .dropdown_menu({
                let editor = editor.clone();
                move |menu, _, _| action_menu(menu, action, &editor)
            });
        let directory = self.directory.read(cx);
        let choices = scope_choices(directory.hosts(), directory.groups());
        let labels: Vec<(RuleScope, String)> = choices
            .into_iter()
            .map(|scope| {
                let label = scope_label(&scope, directory.hosts(), directory.groups());
                (scope, label)
            })
            .collect();
        let current = scope_label(&self.scope, directory.hosts(), directory.groups());
        let selected = self.scope.clone();
        let scope_button = Button::new("rule-scope")
            .label(current)
            .small()
            .dropdown_caret(true)
            .dropdown_menu(move |menu, _, _| scope_menu(menu, &labels, &selected, &editor));
        h_flex()
            .gap_2()
            .child(action_button)
            .child(div().flex_1().child(Input::new(&self.text).small()))
            .child(scope_button)
            .child(
                Button::new("rule-add")
                    .label(t!("rules.add").into_owned())
                    .primary()
                    .small()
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
            .map(|(index, rule)| self.render_rule(index, rule, cx))
            .collect();
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let danger = theme.danger;
        v_flex()
            .w_full()
            .gap_2()
            .when(rows.is_empty(), |list| {
                list.child(
                    div()
                        .text_sm()
                        .text_color(muted)
                        .child(t!("rules.none").into_owned()),
                )
            })
            .children(rows)
            .child(self.render_add_line(cx))
            .when_some(self.error.clone(), |list, error| {
                list.child(div().text_sm().text_color(danger).child(error))
            })
            .child(
                div()
                    .text_xs()
                    .text_color(muted)
                    .child(t!("rules.hint").into_owned()),
            )
    }
}

fn action_menu(
    menu: PopupMenu,
    current: RuleAction,
    editor: &WeakEntity<RulesEditor>,
) -> PopupMenu {
    [RuleAction::Deny, RuleAction::Ask, RuleAction::Allow]
        .into_iter()
        .fold(menu, |menu, action| {
            let editor = editor.clone();
            menu.item(
                PopupMenuItem::new(action_label(action))
                    .checked(action == current)
                    .on_click(move |_, _, cx: &mut App| {
                        let _gone = editor.update(cx, |editor, cx| {
                            editor.action = action;
                            cx.notify();
                        });
                    }),
            )
        })
}

fn scope_menu(
    menu: PopupMenu,
    choices: &[(RuleScope, String)],
    current: &RuleScope,
    editor: &WeakEntity<RulesEditor>,
) -> PopupMenu {
    choices
        .iter()
        .fold(menu.scrollable(true), |menu, (scope, label)| {
            let editor = editor.clone();
            let picked = scope.clone();
            menu.item(
                PopupMenuItem::new(SharedString::from(label.clone()))
                    .checked(scope == current)
                    .on_click(move |_, _, cx: &mut App| {
                        let _gone = editor.update(cx, |editor, cx| {
                            editor.scope = picked.clone();
                            cx.notify();
                        });
                    }),
            )
        })
}
