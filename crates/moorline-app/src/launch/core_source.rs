use crate::app_files::AppDirs;
use moorline_api::KResult;
use moorline_api::core::{Core, CoreConfig};
use moorline_core::WindowCore;

/// Picks how the fake vault starts: `new` (the window's default: create a vault), `locked`
/// (the master password is `moorline`), `open`, or `empty`: open and without a single host, as
/// everybody sees it first.
#[cfg(feature = "fake")]
pub const FAKE_VAULT_ENV: &str = "MOORLINE_FAKE_VAULT";

/// The core for an instance without a window.
#[cfg(feature = "fake")]
pub async fn open_core(config: CoreConfig) -> KResult<Core> {
    Ok(open_window_core(config).await?.core)
}

/// Feature `fake`: the whole core on in-memory fakes with demo data. Nothing is saved.
#[cfg(feature = "fake")]
pub async fn open_window_core(config: CoreConfig) -> KResult<WindowCore> {
    use moorline_testkit::fixtures::Fixtures;
    use moorline_testkit::{FakeCore, VaultStart};
    let mut fixtures = Fixtures::demo();
    let start = match std::env::var(FAKE_VAULT_ENV).as_deref() {
        Ok("open") => VaultStart::Unlocked,
        Ok("empty") => {
            fixtures = Fixtures {
                hosts: Vec::new(),
                groups: Vec::new(),
                identities: Vec::new(),
                snippets: Vec::new(),
                forwards: Vec::new(),
                known_hosts: Vec::new(),
                ..fixtures
            };
            VaultStart::Unlocked
        }
        Ok("locked") => VaultStart::Locked,
        _ if config.headless => VaultStart::Locked,
        _ => VaultStart::Uninitialized,
    };
    tracing::warn!("running on in-memory fakes (feature `fake`): nothing is saved");
    let fake = FakeCore::builder()
        .fixtures(fixtures)
        .vault(start)
        .interaction(config.interaction)
        .approver(config.approver)
        .build();
    super::seed_demo_answers(&fake)?;
    super::run_demo_traffic(&fake);
    let (core, secrets) = (fake.core, fake.identities);
    // As `moorline_core::open` does: a locked vault opens with a key remembered on this device.
    if core.vault.status() == moorline_api::store::VaultStatus::Locked {
        core.vault.unlock_from_keyring().await?;
    }
    Ok(WindowCore { core, secrets })
}

/// The core on the real backends, for an instance without a window.
#[cfg(not(feature = "fake"))]
pub async fn open_core(config: CoreConfig) -> KResult<Core> {
    moorline_core::open(config).await
}

/// The core on the real backends, for the window.
#[cfg(not(feature = "fake"))]
pub async fn open_window_core(config: CoreConfig) -> KResult<WindowCore> {
    moorline_core::open_for_window(config).await
}

/// Where this build keeps its files: the user's folders, or a scratch folder for fake builds so
/// a demo never touches the real vault, token or app path.
pub fn app_dirs() -> std::io::Result<AppDirs> {
    if cfg!(feature = "fake") {
        let root = std::env::temp_dir().join("moorline-fake");
        let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        return Ok(AppDirs {
            config_dir: root.join("config"),
            data_dir: root.join("data"),
            // The keys of the test environment: a demo never opens the user's own.
            ssh_dir: Some(manifest_dir.join("../../testenv/keys")),
        });
    }
    AppDirs::of_this_user()
}
