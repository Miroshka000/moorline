use crate::app_files::AppDirs;
use moorline_api::KResult;
use moorline_api::agent::Approver;
use moorline_api::core::Core;
use moorline_api::interact::Interaction;
use std::sync::Arc;

/// What the core is built from (the input of `moorline_core::open`).
pub struct CoreSetup {
    pub dirs: AppDirs,
    pub interaction: Arc<dyn Interaction>,
    pub approver: Arc<dyn Approver>,
    /// `--headless-agent`: nobody can answer questions.
    pub headless: bool,
}

/// Picks how the fake vault starts: `new` (the window's default: create a vault), `locked`
/// (the master password is `moorline`) or `open`.
#[cfg(feature = "fake")]
pub const FAKE_VAULT_ENV: &str = "MOORLINE_FAKE_VAULT";

/// Round 1: the whole core on in-memory fakes with demo data (feature `fake`). Nothing is saved.
#[cfg(feature = "fake")]
pub fn open_core(setup: CoreSetup) -> KResult<Core> {
    use moorline_testkit::{FakeCore, VaultStart};
    let start = match std::env::var(FAKE_VAULT_ENV).as_deref() {
        Ok("open") => VaultStart::Unlocked,
        Ok("locked") => VaultStart::Locked,
        _ if setup.headless => VaultStart::Locked,
        _ => VaultStart::Uninitialized,
    };
    tracing::warn!("running on in-memory fakes (feature `fake`): nothing is saved");
    Ok(FakeCore::builder()
        .vault(start)
        .interaction(setup.interaction)
        .approver(setup.approver)
        .build()
        .core)
}

/// The real backends are wired by `moorline_core::open` in round 2.
#[cfg(not(feature = "fake"))]
pub fn open_core(setup: CoreSetup) -> KResult<Core> {
    drop(setup);
    Err(moorline_api::KError::Unsupported(
        "this build has no backends yet (moorline_core::open arrives in round 2); \
         build with `--features fake` to run on demo data"
            .to_owned(),
    ))
}

/// Where this build keeps its files: the user's folders, or a scratch folder for fake builds so
/// a demo never touches the real token or app path.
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
