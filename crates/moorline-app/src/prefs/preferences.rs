use crate::agent_modes::save_agent_settings;
use crate::services::Services;
use crate::theme::{apply_appearance, apply_language};
use gpui::{App, Global};
use moorline_api::agent::AgentSettings;
use moorline_api::settings::Settings;

/// What views read while they render: `settings.toml` and, while the vault is open, the agent
/// permissions. Changes apply at once and are saved in the background; a failed save reloads
/// the stored value and leaves the error for the settings tab to show.
pub struct Prefs {
    pub settings: Settings,
    /// `None` until loaded from the unlocked vault.
    pub agent: Option<AgentSettings>,
    /// The last save that failed, shown in the settings tab until the next change.
    pub last_error: Option<String>,
}

impl Global for Prefs {}

impl Prefs {
    /// Reads `settings.toml` (no vault needed) and applies its look and language.
    pub fn install(cx: &mut App) {
        let settings = Services::global(cx).core.settings.get();
        apply_language(settings.language.as_deref());
        apply_appearance(&settings, cx);
        cx.set_global(Self {
            settings,
            agent: None,
            last_error: None,
        });
    }

    pub fn global(cx: &App) -> &Self {
        cx.global::<Self>()
    }

    pub fn settings(cx: &App) -> &Settings {
        &Self::global(cx).settings
    }

    pub fn agent(cx: &App) -> Option<&AgentSettings> {
        Self::global(cx).agent.as_ref()
    }

    /// Changes `settings.toml`: the look and the language follow at once.
    pub fn update_settings(cx: &mut App, change: impl FnOnce(&mut Settings)) {
        let mut next = Self::settings(cx).clone();
        change(&mut next);
        if next == *Self::settings(cx) {
            return;
        }
        let prefs = cx.global_mut::<Self>();
        prefs.settings = next.clone();
        prefs.last_error = None;
        apply_language(next.language.as_deref());
        apply_appearance(&next, cx);
        let core = Services::core(cx);
        let save = Services::call(cx, async move { core.settings.update(next).await });
        cx.spawn(async move |cx| {
            if let Err(error) = save.await {
                tracing::warn!(%error, "saving settings.toml failed");
                cx.update(|cx| {
                    let stored = Services::global(cx).core.settings.get();
                    let prefs = cx.global_mut::<Self>();
                    prefs.settings = stored;
                    prefs.last_error = Some(error.to_string());
                    cx.refresh_windows();
                });
            }
        })
        .detach();
        cx.refresh_windows();
    }

    /// Changes the agent permissions and records `what` in the audit log as the user's change.
    pub fn update_agent(cx: &mut App, what: String, change: impl FnOnce(&mut AgentSettings)) {
        let Some(mut next) = Self::agent(cx).cloned() else {
            return;
        };
        change(&mut next);
        if Some(&next) == Self::agent(cx) {
            return;
        }
        let prefs = cx.global_mut::<Self>();
        prefs.agent = Some(next.clone());
        prefs.last_error = None;
        let core = Services::core(cx);
        let save = Services::call(
            cx,
            async move { save_agent_settings(&core, next, what).await },
        );
        cx.spawn(async move |cx| {
            if let Err(error) = save.await {
                tracing::warn!(%error, "saving agent settings failed");
                cx.update(|cx| {
                    cx.global_mut::<Self>().last_error = Some(error.to_string());
                    Self::reload_agent(cx);
                });
            }
        })
        .detach();
        cx.refresh_windows();
    }

    /// Reads the agent permissions from the vault (after unlock, or when they changed).
    pub fn reload_agent(cx: &mut App) {
        let core = Services::core(cx);
        let load = Services::call(cx, async move { core.hosts.agent_settings().await });
        cx.spawn(async move |cx| {
            let loaded = load.await;
            cx.update(|cx| {
                let prefs = cx.global_mut::<Self>();
                match loaded {
                    Ok(agent) => prefs.agent = Some(agent),
                    Err(error) => {
                        tracing::debug!(%error, "agent settings unavailable");
                        prefs.agent = None;
                    }
                }
                cx.refresh_windows();
            });
        })
        .detach();
    }

    /// Re-reads `settings.toml` after another writer changed it.
    pub fn reload_settings(cx: &mut App) {
        let stored = Services::global(cx).core.settings.get();
        if stored == *Self::settings(cx) {
            return;
        }
        apply_language(stored.language.as_deref());
        apply_appearance(&stored, cx);
        cx.global_mut::<Self>().settings = stored;
        cx.refresh_windows();
    }

    /// Forgets the agent permissions when the vault locks.
    pub fn forget_agent(cx: &mut App) {
        cx.global_mut::<Self>().agent = None;
        cx.refresh_windows();
    }
}
