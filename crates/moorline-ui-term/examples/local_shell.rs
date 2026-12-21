//! The terminal view on the real terminal backends of `moorline-term` (P5): a wezterm model
//! and a shell in a local pty. Run vim, htop, nano or less: the TUI bar shows their buttons.
//! Hosts, vault and the rest stay fakes.
//!
//! ```text
//! cargo run -p moorline-ui-term --example local_shell --features local-shell
//! cargo run -p moorline-ui-term --example local_shell --features local-shell -- --dark --ru
//! cargo run -p moorline-ui-term --example local_shell --features local-shell -- --shell PROGRAM
//! ```
//!
//! Without `--shell` it runs the login shell: PowerShell on Windows, where vim, nano, less and
//! htop are usually not on the `PATH`. `PROGRAM` is a command line (a path with spaces goes in
//! double quotes); pick a shell that has the apps, for example (PowerShell or bash quoting):
//!
//! ```text
//! --shell '"C:\Program Files\Git\usr\bin\bash.exe" -i'   # Git for Windows: vim, nano, less
//! --shell wsl                                             # the default WSL distribution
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
    let source = TerminalSource::Local {
        program: support::arg_value("--shell"),
        cwd: None,
    };
    support::run(core, source, options)
}
