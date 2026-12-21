use crate::app_files::AppDirs;
use moorline_api::KResult;
use moorline_api::core::{Core, CoreConfig};

/// Picks how the fake vault starts: `new` (the window's default: create a vault), `locked`
/// (the master password is `moorline`) or `open`.
#[cfg(feature = "fake")]
pub const FAKE_VAULT_ENV: &str = "MOORLINE_FAKE_VAULT";

/// Feature `fake`: the whole core on in-memory fakes with demo data. Nothing is saved.
#[cfg(feature = "fake")]
pub async fn open_core(config: CoreConfig) -> KResult<Core> {
    use moorline_testkit::{FakeCore, VaultStart};
    let start = match std::env::var(FAKE_VAULT_ENV).as_deref() {
        Ok("open") => VaultStart::Unlocked,
        Ok("locked") => VaultStart::Locked,
        _ if config.headless => VaultStart::Locked,
        _ => VaultStart::Uninitialized,
    };
    tracing::warn!("running on in-memory fakes (feature `fake`): nothing is saved");
    let core = FakeCore::builder()
        .vault(start)
        .interaction(config.interaction)
        .approver(config.approver)
        .build()
        .core;
    // As `moorline_core::open` does: a locked vault opens with a key remembered on this device.
    if core.vault.status() == moorline_api::store::VaultStatus::Locked {
        core.vault.unlock_from_keyring().await?;
    }
    Ok(core)
}

/// The core on the real backends.
#[cfg(not(feature = "fake"))]
pub async fn open_core(config: CoreConfig) -> KResult<Core> {
    moorline_core::open(config).await
}

/// Where this build keeps its files: the user's folders, or a scratch folder for fake builds so
/// a demo never touches the real vault, token or app path.
pub fn app_dirs() -> std::io::Result<AppDirs> {
    if cfg!(feature = "fake") {
        let root = std::env::temp_dir().join("moorline-fake");
        return Ok(AppDirs {
            config_dir: root.join("config"),
            data_dir: root.join("data"),
        });
    }
    AppDirs::of_this_user()
}
