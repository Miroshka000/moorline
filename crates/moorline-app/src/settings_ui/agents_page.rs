use super::{
    AuditView, RulesEditor, SensitivePaths, TokenView, local_access_from_key, local_access_key,
    local_access_options, mode_from_key, mode_options,
};
use crate::agent_modes::{mode_description, mode_key, mode_label, needs_confirmation};
use crate::confirm::{Confirmation, confirm_in_active_window};
use crate::prefs::Prefs;
use gpui::{App, Entity, SharedString};
use gpui_component::setting::{
    NumberFieldOptions, SettingField, SettingGroup, SettingItem, SettingPage,
};
use moorline_api::agent::{AgentMode, AgentSettings, LocalAccessMode};
use rust_i18n::t;

/// Approval timeouts the field accepts, in seconds.
const TIMEOUT_RANGE: (f64, f64) = (10., 600.);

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
    SettingPage::new(t!("settings.agents").into_owned())
        .group(permissions_group())
        .group(custom_group(
            t!("settings.rules").into_owned(),
            parts.rules.clone(),
        ))
        .group(custom_group(
            t!("settings.sensitive_paths").into_owned(),
            parts.paths.clone(),
        ))
        .group(custom_group(
            t!("settings.token").into_owned(),
            parts.token.clone(),
        ))
        .group(custom_group(
            t!("settings.audit").into_owned(),
            parts.audit.clone(),
        ))
}

fn custom_group<V: gpui::Render>(title: String, view: Entity<V>) -> SettingGroup {
    SettingGroup::new()
        .title(title)
        .item(SettingItem::render(move |_, _, _| view.clone()))
}

fn permissions_group() -> SettingGroup {
    SettingGroup::new()
        .item(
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
            .description(t!("settings.default_mode_hint").into_owned()),
        )
        .item(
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
            .description(t!("settings.local_access_hint").into_owned()),
        )
        .item(
            SettingItem::new(
                t!("settings.dangerous_in_bypass").into_owned(),
                SettingField::switch(
                    |cx| Prefs::agent(cx).is_none_or(|a| a.dangerous_asks_in_bypass),
                    |on, cx| {
                        let confirm =
                            weakening(t!("settings.dangerous_off_title").into_owned(), !on);
                        set_flag(cx, "dangerous_asks_in_bypass", on, confirm, |a, on| {
                            a.dangerous_asks_in_bypass = on;
                        });
                    },
                ),
            )
            .description(t!("settings.dangerous_in_bypass_hint").into_owned()),
        )
        .item(
            SettingItem::new(
                t!("settings.confirm_signatures").into_owned(),
                SettingField::switch(
                    |cx| Prefs::agent(cx).is_none_or(|a| a.confirm_all_agent_signatures),
                    |on, cx| {
                        let confirm =
                            weakening(t!("settings.signatures_off_title").into_owned(), !on);
                        set_flag(cx, "confirm_all_agent_signatures", on, confirm, |a, on| {
                            a.confirm_all_agent_signatures = on;
                        });
                    },
                ),
            )
            .description(t!("settings.confirm_signatures_hint").into_owned()),
        )
        .item(
            SettingItem::new(
                t!("settings.approval_timeout").into_owned(),
                SettingField::number_input(
                    NumberFieldOptions {
                        min: TIMEOUT_RANGE.0,
                        max: TIMEOUT_RANGE.1,
                        step: 5.,
                    },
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
            .description(t!("settings.approval_timeout_hint").into_owned()),
        )
}

fn agent_key(cx: &App, key: impl Fn(&AgentSettings) -> &'static str) -> SharedString {
    SharedString::new_static(Prefs::agent(cx).map_or("", key))
}

/// A confirmation when the change gives agents more room, `None` otherwise.
fn weakening(title: String, loosens: bool) -> Option<Confirmation> {
    loosens.then(|| Confirmation {
        title,
        description: t!("settings.weakening_hint").into_owned(),
        confirm_label: t!("settings.weakening_confirm").into_owned(),
    })
}

fn set_flag(
    cx: &mut App,
    name: &'static str,
    on: bool,
    confirmation: Option<Confirmation>,
    apply: impl Fn(&mut AgentSettings, bool) + Send + Sync + 'static,
) {
    let Some(changes) = Prefs::agent(cx).map(|a| {
        let mut probe = a.clone();
        apply(&mut probe, on);
        probe != *a
    }) else {
        return;
    };
    if !changes {
        return;
    }
    let save = move |cx: &mut App| {
        let what = format!("{name}: {} -> {on}", !on);
        Prefs::update_agent(cx, what, move |a| apply(a, on));
    };
    match confirmation {
        Some(confirmation) => confirm_in_active_window(confirmation, cx, save),
        None => save(cx),
    }
}

fn set_default_mode(mode: AgentMode, cx: &mut App) {
    let Some(before) = Prefs::agent(cx).map(|a| a.default_mode) else {
        return;
    };
    let save = move |cx: &mut App| {
        let what = format!("default_mode: {} -> {}", mode_key(before), mode_key(mode));
        Prefs::update_agent(cx, what, move |a| a.default_mode = mode);
    };
    if needs_confirmation(before, mode) {
        let confirmation = Confirmation {
            title: t!("settings.default_bypass_title", mode = mode_label(mode)).into_owned(),
            description: format!(
                "{} {}",
                mode_description(mode),
                t!("settings.weakening_hint")
            ),
            confirm_label: t!("settings.weakening_confirm").into_owned(),
        };
        confirm_in_active_window(confirmation, cx, save);
    } else {
        save(cx);
    }
}

fn set_local_access(mode: LocalAccessMode, cx: &mut App) {
    let Some(before) = Prefs::agent(cx).map(|a| a.local_access) else {
        return;
    };
    if before == mode {
        return;
    }
    let save = move |cx: &mut App| {
        let what = format!(
            "local_access: {} -> {}",
            local_access_key(before),
            local_access_key(mode)
        );
        Prefs::update_agent(cx, what, move |a| a.local_access = mode);
    };
    if mode == LocalAccessMode::Auto {
        let confirmation = Confirmation {
            title: t!("settings.local_auto_title").into_owned(),
            description: t!("settings.local_auto_hint").into_owned(),
            confirm_label: t!("settings.weakening_confirm").into_owned(),
        };
        confirm_in_active_window(confirmation, cx, save);
    } else {
        save(cx);
    }
}
