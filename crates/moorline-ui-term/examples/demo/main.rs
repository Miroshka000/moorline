//! The terminal view on in-memory fakes: the demo screen (colours, styles, a link, an image),
//! a pretend shell whose commands show the TUI buttons, links, clipboard and notification
//! questions, and long scrollback.
//!
//! ```text
//! cargo run -p moorline-ui-term --example demo                      # pretend local shell
//! cargo run -p moorline-ui-term --example demo -- --lines 100000    # 100k lines to scroll
//! cargo run -p moorline-ui-term --example demo -- --host            # fixture host web-1
//! cargo run -p moorline-ui-term --example demo -- --dark --ru       # dark theme, Russian
//! ```

mod demo_shell;
#[path = "../support/mod.rs"]
mod support;

use demo_shell::DemoShells;
use moorline_api::core::Core;
use moorline_testkit::fake_core;
use moorline_testkit::fixtures::ids::WEB_1;
use moorline_ui_term::TerminalSource;
use std::sync::Arc;

fn main() -> std::io::Result<()> {
    let options = support::Options::from_args();
    let preload_lines = arg_value("--lines")
        .and_then(|lines| lines.parse().ok())
        .unwrap_or(0);
    let core = Core {
        local_shells: Arc::new(DemoShells { preload_lines }),
        ..fake_core()
    };
    let source = if std::env::args().any(|arg| arg == "--host") {
        TerminalSource::Host(WEB_1)
    } else {
        TerminalSource::local()
    };
    support::run(core, source, options)
}

/// The value after `flag`, if given.
fn arg_value(flag: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    args.iter()
        .position(|arg| arg == flag)
        .and_then(|i| args.get(i + 1).cloned())
}
