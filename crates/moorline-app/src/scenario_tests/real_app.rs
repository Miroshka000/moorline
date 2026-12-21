//! The app's window on the real backends (`launch::backends`) in a scratch folder, for the
//! scenarios against the testenv servers: the vault key stays out of the OS keyring, the master
//! password is cheap to check, the user's own SSH agent and keys stay out of the way.

use super::*;
use crate::launch::backends::{BackendOptions, open_with};
use moorline_api::core::{Core, CoreConfig};
use moorline_ssh::{SshOptions, SystemAgent};
use moorline_vault::{KdfParams, MemoryKeyStore};

/// A step against a real server may take this long (connects, transfers).
pub(super) const REAL_STEP_TIMEOUT: Duration = Duration::from_secs(60);

/// The app's window on real backends.
pub(super) struct RealApp {
    pub core: Core,
    pub runtime: tokio::runtime::Runtime,
    pub shell: Entity<AppShell>,
    pub dirs: tempfile::TempDir,
    // Last field: released after the backend runtime has shut down.
    _one_window: MutexGuard<'static, ()>,
}

/// Opens the window on the real backends with a new (uninitialized) vault.
pub(super) fn open_real_app(cx: &mut TestAppContext) -> (RealApp, &mut VisualTestContext) {
    let one_window = ONE_WINDOW_AT_A_TIME
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build()
        .expect("a test runtime");
    let dirs = tempfile::tempdir().expect("a scratch folder");
    let app_dirs = AppDirs {
        config_dir: dirs.path().join("config"),
        data_dir: dirs.path().join("data"),
    };
    let (approvals, feed_updates) = ApprovalBroker::new();
    let (interaction, questions) = InteractionBroker::new();
    let config = CoreConfig {
        data_dir: app_dirs.data_dir.clone(),
        config_dir: app_dirs.config_dir.clone(),
        interaction,
        approver: approvals.clone(),
        headless: false,
    };
    let core = runtime
        .block_on(open_with(config, test_options()))
        .expect("the real backends open in a scratch folder");
    cx.executor().allow_parking();
    let (installed, handle) = (core.clone(), runtime.handle().clone());
    cx.update(|cx| {
        init_ui(cx);
        cx.set_reduce_motion(true);
        let bridge = BridgeControl::default();
        Services::install(installed, handle, approvals, app_dirs, bridge, cx);
        Prefs::install(cx);
    });
    let mut shell = None;
    let (_, window) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| AppShell::new(feed_updates, questions, window, cx));
        shell = Some(view.clone());
        Root::new(view, window, cx)
    });
    let app = RealApp {
        core,
        runtime,
        shell: shell.expect("the window built its shell"),
        dirs,
        _one_window: one_window,
    };
    (app, window)
}

/// No OS keyring, a cheap master password, no system agent or default keys.
fn test_options() -> BackendOptions {
    BackendOptions {
        device_keys: Arc::new(MemoryKeyStore::new()),
        kdf: KdfParams {
            memory_kib: 8 * 1024,
            iterations: 1,
            parallelism: 1,
        },
        ssh: SshOptions {
            system_agent: SystemAgent::Off,
            default_keys_dir: None,
            ..SshOptions::default()
        },
    }
}

impl RealApp {
    pub fn workspace(&self, cx: &mut VisualTestContext) -> Entity<Workspace> {
        cx.read(|cx| self.shell.read(cx).workspace().cloned())
            .expect("the workspace shows")
    }
}

/// [`settle`] with the patience of a real server.
pub(super) fn settle_real(
    cx: &mut VisualTestContext,
    mut done: impl FnMut(&mut VisualTestContext) -> bool,
) -> bool {
    let started = std::time::Instant::now();
    while started.elapsed() < REAL_STEP_TIMEOUT {
        if settle(cx, &mut done) {
            return true;
        }
    }
    false
}

/// Clicks a field drawn with `selector` and types `text` over what it holds.
pub(super) fn type_into(cx: &mut VisualTestContext, selector: &'static str, text: &str) {
    assert!(click(cx, selector), "{selector} is drawn");
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input(text);
    frame(cx);
}
