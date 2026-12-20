//! The terminal view on the real terminal backends of `moorline-term` (P5): a wezterm model
//! and the user's login shell in a pty. Run vim, htop or nano: the TUI bar shows their buttons.
//! Hosts, vault and the rest stay fakes.
//!
//! ```text
//! cargo run -p moorline-ui-term --example local_shell --features local-shell [-- --dark --ru]
//! ```
//!
//! Needs `moorline-term` from package P5 (merged with the other packages of round 1).

mod support;

use moorline_api::core::Core;
use moorline_term::{PtyShells, TuiProfileSet, WeztermTerminals};
use moorline_testkit::fake_core;
use moorline_ui_term::TerminalSource;
use std::sync::Arc;

fn main() -> std::io::Result<()> {
    let options = support::Options::from_args();
    // Built-in profiles plus the user's own, as the app loads them.
    let profiles_dir = std::env::temp_dir().join("moorline-ui-term-profiles");
    let tui_profiles = TuiProfileSet::load(&profiles_dir);
    for problem in tui_profiles.problems() {
        eprintln!("TUI profile skipped: {problem:?}");
    }
    let core = Core {
        terminals: Arc::new(WeztermTerminals::new()),
        local_shells: Arc::new(PtyShells::new()),
        tui_profiles: Arc::new(tui_profiles),
        ..fake_core()
    };
    support::run(core, TerminalSource::local(), options)
}
