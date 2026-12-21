//! Pieces of the rules editor: a saved rule's row and the action and scope menus of the add line.

use super::{RulesEditor, action_label, scope_choices, scope_label};
use crate::approvals::escape_hidden;
use crate::hosts::HostDirectory;
use gpui::{
    AnyElement, App, Context, Entity, IntoElement, ParentElement, SharedString, Styled, WeakEntity,
};
use gpui_component::ActiveTheme as _;
use gpui_component::menu::{DropdownMenu as _, PopupMenu, PopupMenuItem};
use moorline_api::agent::{PermissionRule, RuleAction, RuleScope};
use moorline_ui_panels::look::{
    Column, IconName, Touch, cell, format_date, icon_button, mono_text, quiet_text, row_end,
    row_line, table_row, text_button,
};
use rust_i18n::t;

/// "Ask", "Allow", "Deny" under each other.
const ACTION: Column = Column::Fixed(84.);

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
    let details = quiet_text(rule_details(rule, directory, cx), cx).into_any_element();
    let remove = icon_button(
        ("remove-rule", index),
        IconName::Trash,
        t!("rules.remove").into_owned(),
    )
    .on_click(cx.listener(move |this, _, _, cx| this.remove(index, cx)));
    let action = cell(ACTION)
        .text_sm()
        .text_color(action_color)
        .child(action_label(rule.action));
    let touch = Touch::default();
    let line = row_line()
        .child(action)
        .child(mono_text(escape_hidden(&rule.to_string()), cx).flex_1())
        .child(row_end(&touch, false, Some(details), vec![remove]));
    table_row(("rule", index), false, &touch, cx)
        .child(line)
        .into_any_element()
}

/// `host web-1 · client claude-code · until 2026-12-21 10:00`.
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
        details.push(t!("rules.until", time = format_date(until)).into_owned());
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
    text_button("rule-scope", current)
        .dropdown_caret()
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
