//! TUI button profiles: the built-in ones plus the user's `<config_dir>/profiles/*.toml`.

use moorline_api::paths::PROFILES_DIR_NAME;
use moorline_api::{KError, KResult};
use moorline_term::TuiProfileSet;
use std::path::Path;

/// Reads the user's profiles on a blocking thread. Files that do not parse are skipped and logged;
/// the settings screen can list them later.
pub(crate) async fn load_tui_profiles(config_dir: &Path) -> KResult<TuiProfileSet> {
    let dir = config_dir.join(PROFILES_DIR_NAME);
    let profiles = tokio::task::spawn_blocking(move || TuiProfileSet::load(&dir))
        .await
        .map_err(|error| KError::Internal(format!("loading TUI profiles: {error}")))?;
    for problem in profiles.problems() {
        tracing::warn!(%problem, "TUI profile skipped");
    }
    Ok(profiles)
}
