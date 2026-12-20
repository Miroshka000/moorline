//! Pieces of the rules editor: a saved rule's row and the action and scope menus of the add line.

use super::{RulesEditor, action_label, scope_choices, scope_label};
use crate::approvals::escape_hidden;
use crate::hosts::HostDirectory;
use gpui::{
    AnyElement, App, Context, Entity, IntoElement, ParentElement, SharedString, Styled, WeakEntity,
    div,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_component::{ActiveTheme as _, Sizable as _, h_flex};
use moorline_api::agent::{PermissionRule, RuleAction, RuleScope};
use rust_i18n::t;

/// A saved rule: its action, the rule as written, scope, client and expiry, and "remove".
pub fn rule_row(
    index: usize,
    rule: &PermissionRule,
    directory: &Entity<HostDirectory>,
    cx: &mut Context<RulesEditor>,
) -> AnyElement {
    let theme = cx.theme();
    let action_color = match rule.action {
        RuleAction::Deny => theme.danger,
        RuleAction::Ask => theme.warning,
        RuleAction::Allow => theme.foreground,
    };
    let details = rule_details(rule, directory, cx);
    let remove = Button::new(("remove-rule", index))
        .label(t!("rules.remove").into_owned())
        .ghost()
        .xsmall()
        .on_click(cx.listener(move |this, _, _, cx| this.remove(index, cx)));
    let theme = cx.theme();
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
                .child(details),
        )
        .child(remove)
        .into_any_element()
}

/// `host web-1 · client claude-code · until 2026-12-21 10:00 UTC`.
fn rule_details(rule: &PermissionRule, directory: &Entity<HostDirectory>, cx: &App) -> String {
    let directory = directory.read(cx);
    let mut details = vec![scope_label(
        &rule.scope,
        directory.hosts(),
        directory.groups(),
    )];
    if let Some(client) = &rule.client {
        details.push(t!("rules.client", client = escape_hidden(client)).into_owned());
    }
    if let Some(until) = rule.expires_at {
        let until = until.format("%Y-%m-%d %H:%M UTC").to_string();
        details.push(t!("rules.until", time = until).into_owned());
    }
    details.join(" · ")
}

/// The scope of a new rule: everywhere, this computer, a host, a group or a tag.
pub fn scope_button(editor: &RulesEditor, cx: &mut Context<RulesEditor>) -> impl IntoElement {
    let directory = editor.directory.read(cx);
    let (hosts, groups) = (directory.hosts(), directory.groups());
    let labels: Vec<(RuleScope, String)> = scope_choices(hosts, groups)
        .into_iter()
        .map(|scope| {
            let label = scope_label(&scope, hosts, groups);
            (scope, label)
        })
        .collect();
    let current = scope_label(&editor.scope, hosts, groups);
    let selected = editor.scope.clone();
    let weak = cx.weak_entity();
    Button::new("rule-scope")
        .label(current)
        .small()
        .dropdown_caret(true)
        .dropdown_menu(move |menu, _, _| scope_menu(menu, &labels, &selected, &weak))
}

/// Deny, ask or allow for a new rule.
pub fn action_menu(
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
