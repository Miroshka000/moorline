use crate::agent_modes::save_agent_settings;
use crate::services::Services;
use crate::theme::{apply_appearance, apply_language};
use gpui::{App, Global};
use moorline_api::agent::AgentSettings;
use moorline_api::settings::Settings;
use std::sync::Arc;
use tokio::sync::Mutex;

/// What views read while they render: `settings.toml` and, while the vault is open, the agent
/// permissions. A change applies to the copy here at once and is saved in the background as a
/// read-modify-write of the stored value, one save at a time, so quick changes never overwrite
/// each other. When the last save is done the copy is read back from the store.
pub struct Prefs {
    pub settings: Settings,
    /// `None` until loaded from the unlocked vault.
    pub agent: Option<AgentSettings>,
    /// The last save that failed, shown in the settings tab until the next change.
    pub last_error: Option<String>,
    settings_saves: SaveLine,
    agent_saves: SaveLine,
}

/// Saves of one store: they take turns, and the copy is not reloaded while any is running.
#[derive(Default)]
struct SaveLine {
    turn: Arc<Mutex<()>>,
    running: usize,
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
            settings_saves: SaveLine::default(),
            agent_saves: SaveLine::default(),
        });
    }

    /// The preferences of this app.
    pub fn global(cx: &App) -> &Self {
        cx.global::<Self>()
    }

    /// `settings.toml` as the views see it.
    pub fn settings(cx: &App) -> &Settings {
        &Self::global(cx).settings
    }

    /// The agent permissions, `None` while the vault is closed.
    pub fn agent(cx: &App) -> Option<&AgentSettings> {
        Self::global(cx).agent.as_ref()
    }

    /// Changes `settings.toml`: the look and the language follow at once.
    pub fn update_settings(cx: &mut App, change: impl Fn(&mut Settings) + Send + Sync + 'static) {
        let mut next = Self::settings(cx).clone();
        change(&mut next);
        if next == *Self::settings(cx) {
            return;
        }
        apply_language(next.language.as_deref());
        apply_appearance(&next, cx);
        let prefs = cx.global_mut::<Self>();
        prefs.settings = next;
        prefs.last_error = None;
        prefs.settings_saves.running += 1;
        let turn = Arc::clone(&prefs.settings_saves.turn);
        let core = Services::core(cx);
        let save = Services::call(cx, async move {
            let _turn = turn.lock().await;
            let mut stored = core.settings.get();
            change(&mut stored);
            core.settings.update(stored).await
        });
        cx.spawn(async move |cx| {
            let saved = save.await;
            cx.update(|cx| {
                let prefs = cx.global_mut::<Self>();
                prefs.settings_saves.running -= 1;
                if let Err(error) = saved {
                    tracing::warn!(%error, "saving settings.toml failed");
                    prefs.last_error = Some(error.to_string());
                }
                Self::reload_settings(cx);
            });
        })
        .detach();
        cx.refresh_windows();
    }

    /// Changes the agent permissions and records `what` in the audit log as the user's change.
    pub fn update_agent(
        cx: &mut App,
        what: String,
        change: impl Fn(&mut AgentSettings) + Send + Sync + 'static,
    ) {
        let Some(mut next) = Self::agent(cx).cloned() else {
            return;
        };
        change(&mut next);
        if Some(&next) == Self::agent(cx) {
            return;
        }
        let prefs = cx.global_mut::<Self>();
        prefs.agent = Some(next);
        prefs.last_error = None;
        prefs.agent_saves.running += 1;
        let turn = Arc::clone(&prefs.agent_saves.turn);
        let core = Services::core(cx);
        let save = Services::call(cx, async move {
            let _turn = turn.lock().await;
            let mut stored = core.hosts.agent_settings().await?;
            change(&mut stored);
            save_agent_settings(&core, stored, what).await
        });
        cx.spawn(async move |cx| {
            let saved = save.await;
            cx.update(|cx| {
                let prefs = cx.global_mut::<Self>();
                prefs.agent_saves.running -= 1;
                if let Err(error) = saved {
                    tracing::warn!(%error, "saving agent settings failed");
                    prefs.last_error = Some(error.to_string());
                }
                Self::reload_agent(cx);
            });
        })
        .detach();
        cx.refresh_windows();
    }

    /// Reads the agent permissions from the vault (after unlock, or when they changed), unless
    /// the user's own changes are still being saved: the last save reads them back.
    pub fn reload_agent(cx: &mut App) {
        if Self::global(cx).agent_saves.running > 0 {
            return;
        }
        let core = Services::core(cx);
        let load = Services::call(cx, async move { core.hosts.agent_settings().await });
        cx.spawn(async move |cx| {
            let loaded = load.await;
            cx.update(|cx| {
                let prefs = cx.global_mut::<Self>();
                if prefs.agent_saves.running > 0 {
                    return;
                }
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

    /// Re-reads `settings.toml` after another writer changed it (not while saves run).
    pub fn reload_settings(cx: &mut App) {
        if Self::global(cx).settings_saves.running > 0 {
            return;
        }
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
