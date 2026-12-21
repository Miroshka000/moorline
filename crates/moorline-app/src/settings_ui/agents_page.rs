use super::{
    AuditView, RulesEditor, SensitivePaths, TokenView, local_access_from_key, local_access_key,
    local_access_options, mode_from_key, mode_options, set_default_mode, set_flag,
    set_local_access, weakening,
};
use crate::agent_modes::mode_key;
use crate::prefs::Prefs;
use gpui::{App, Entity, SharedString};
use gpui_component::setting::{
    NumberFieldOptions, SettingField, SettingGroup, SettingItem, SettingPage,
};
use moorline_api::agent::AgentSettings;
use rust_i18n::t;

/// Approval timeouts the field accepts, in seconds.
const TIMEOUT_RANGE: (f64, f64) = (10., 600.);
/// The id of the rules editor's item: Settings open there for "Agent settings".
pub const RULES_ITEM_ID: &str = "settings-agent-rules";

/// The custom parts of the agents page.
pub struct AgentsParts {
    pub rules: Entity<RulesEditor>,
    pub paths: Entity<SensitivePaths>,
    pub token: Entity<TokenView>,
    pub audit: Entity<AuditView>,
}

/// Settings → Agents: default mode, local files, Dangerous in "no questions", timeout, signature
/// checks, rules, sensitive paths, the bridge token and the journal.
pub fn agents_page(parts: &AgentsParts) -> SettingPage {
    let rules = t!("settings.rules").into_owned();
    let paths = t!("settings.sensitive_paths").into_owned();
    let token = t!("settings.token").into_owned();
    let audit = t!("settings.audit").into_owned();
    SettingPage::new(t!("settings.agents").into_owned())
        .group(permissions_group())
        .group(custom_group(RULES_ITEM_ID, rules, parts.rules.clone()))
        .group(custom_group(
            "settings-agent-paths",
            paths,
            parts.paths.clone(),
        ))
        .group(custom_group(
            "settings-agent-token",
            token,
            parts.token.clone(),
        ))
        .group(custom_group(
            "settings-agent-audit",
            audit,
            parts.audit.clone(),
        ))
}

fn custom_group<V: gpui::Render>(id: &'static str, title: String, view: Entity<V>) -> SettingGroup {
    SettingGroup::new()
        .title(title)
        .item(SettingItem::render(move |_, _, _| view.clone()).id(id))
}

fn permissions_group() -> SettingGroup {
    SettingGroup::new()
        .item(default_mode_item())
        .item(local_access_item())
        .item(flag_item(
            t!("settings.dangerous_in_bypass").into_owned(),
            t!("settings.dangerous_in_bypass_hint").into_owned(),
            |a| a.dangerous_asks_in_bypass,
            |on, cx| {
                let confirm = weakening(t!("settings.dangerous_off_title").into_owned(), !on);
                set_flag(cx, "dangerous_asks_in_bypass", on, confirm, |a, on| {
                    a.dangerous_asks_in_bypass = on;
                });
            },
        ))
        .item(flag_item(
            t!("settings.confirm_signatures").into_owned(),
            t!("settings.confirm_signatures_hint").into_owned(),
            |a| a.confirm_all_agent_signatures,
            |on, cx| {
                let confirm = weakening(t!("settings.signatures_off_title").into_owned(), !on);
                set_flag(cx, "confirm_all_agent_signatures", on, confirm, |a, on| {
                    a.confirm_all_agent_signatures = on;
                });
            },
        ))
        .item(timeout_item())
}

fn default_mode_item() -> SettingItem {
    SettingItem::new(
        t!("settings.default_mode").into_owned(),
        SettingField::dropdown(
            mode_options(),
            |cx| agent_key(cx, |a| mode_key(a.default_mode)),
            |key, cx| {
                if let Some(mode) = mode_from_key(&key) {
                    set_default_mode(mode, cx);
                }
            },
        ),
    )
    .description(t!("settings.default_mode_hint").into_owned())
}

fn local_access_item() -> SettingItem {
    SettingItem::new(
        t!("settings.local_access").into_owned(),
        SettingField::dropdown(
            local_access_options(),
            |cx| agent_key(cx, |a| local_access_key(a.local_access)),
            |key, cx| {
                if let Some(mode) = local_access_from_key(&key) {
                    set_local_access(mode, cx);
                }
            },
        ),
    )
    .description(t!("settings.local_access_hint").into_owned())
}

/// A switch over one flag of the agent settings; shown on while the settings are not loaded,
/// the safe side.
fn flag_item(
    title: String,
    description: String,
    read: impl Fn(&AgentSettings) -> bool + 'static,
    write: impl Fn(bool, &mut App) + 'static,
) -> SettingItem {
    SettingItem::new(
        title,
        SettingField::switch(move |cx| Prefs::agent(cx).is_none_or(&read), write),
    )
    .description(description)
}

fn timeout_item() -> SettingItem {
    let options = NumberFieldOptions {
        min: TIMEOUT_RANGE.0,
        max: TIMEOUT_RANGE.1,
        step: 5.,
    };
    SettingItem::new(
        t!("settings.approval_timeout").into_owned(),
        SettingField::number_input(
            options,
            |cx| Prefs::agent(cx).map_or(0., |a| f64::from(a.approval_timeout_secs)),
            |secs, cx| {
                let secs = secs.round().clamp(TIMEOUT_RANGE.0, TIMEOUT_RANGE.1) as u32;
                let Some(before) = Prefs::agent(cx).map(|a| a.approval_timeout_secs) else {
                    return;
                };
                let what = format!("approval_timeout_secs: {before} -> {secs}");
                Prefs::update_agent(cx, what, move |a| a.approval_timeout_secs = secs);
            },
        ),
    )
    .description(t!("settings.approval_timeout_hint").into_owned())
}

fn agent_key(cx: &App, key: impl Fn(&AgentSettings) -> &'static str) -> SharedString {
    SharedString::new_static(Prefs::agent(cx).map_or("", key))
}
