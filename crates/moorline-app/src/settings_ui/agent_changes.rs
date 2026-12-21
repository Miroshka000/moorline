//! Changes to the agent settings from Settings → Agents: each one is saved and audited as the
//! user's, and those that give agents more room ask first.

use super::local_access_key;
use crate::agent_modes::{mode_description, mode_key, mode_label, needs_confirmation};
use crate::confirm::{Confirmation, confirm_in_active_window};
use crate::prefs::Prefs;
use gpui::App;
use moorline_api::agent::{AgentMode, AgentSettings, LocalAccessMode};
use rust_i18n::t;

/// A confirmation when the change gives agents more room, `None` otherwise.
pub fn weakening(title: String, loosens: bool) -> Option<Confirmation> {
    loosens.then(|| Confirmation {
        title,
        description: t!("settings.weakening_hint").into_owned(),
        confirm_label: t!("settings.weakening_confirm").into_owned(),
    })
}

/// Sets the flag `name` through `apply`, after `confirmation` when there is one.
pub fn set_flag(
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

/// The mode new hosts get; "no questions" asks first.
pub fn set_default_mode(mode: AgentMode, cx: &mut App) {
    let Some(before) = Prefs::agent(cx).map(|a| a.default_mode) else {
        return;
    };
    let save = move |cx: &mut App| {
        let what = format!("default_mode: {} -> {}", mode_key(before), mode_key(mode));
        Prefs::update_agent(cx, what, move |a| a.default_mode = mode);
    };
    if !needs_confirmation(before, mode) {
        save(cx);
        return;
    }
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
}

/// Files on this computer: "ask" or "auto"; "auto" asks first.
pub fn set_local_access(mode: LocalAccessMode, cx: &mut App) {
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
    if mode != LocalAccessMode::Auto {
        save(cx);
        return;
    }
    let confirmation = Confirmation {
        title: t!("settings.local_auto_title").into_owned(),
        description: t!("settings.local_auto_hint").into_owned(),
        confirm_label: t!("settings.weakening_confirm").into_owned(),
    };
    confirm_in_active_window(confirmation, cx, save);
}
