//! Starting the process: the command line, the backend runtime, the core, then the window or the
//! headless agent host.

mod core_source;
#[cfg(feature = "fake")]
mod demo_answers;
#[cfg(feature = "fake")]
mod demo_traffic;
mod first_bounds;
mod gui;
mod headless;
mod launch_mode;

pub use core_source::*;
#[cfg(feature = "fake")]
use demo_answers::seed_demo_answers;
#[cfg(feature = "fake")]
use demo_traffic::run_demo_traffic;
pub use gui::*;
pub use headless::*;
pub use launch_mode::*;

use tokio::runtime::{Builder, Runtime};

/// Worker threads of the backend runtime: SSH, SFTP and the agent are I/O-bound.
const BACKEND_THREADS: usize = 4;

/// Parses the command line and runs the window or the headless agent host.
pub fn run() -> anyhow::Result<()> {
    let args = parse_launch_args(std::env::args_os().skip(1));
    match args.mode {
        LaunchMode::Version => {
            println!("moorline {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        LaunchMode::Help => {
            println!("{USAGE}");
            return Ok(());
        }
        LaunchMode::Gui | LaunchMode::HeadlessAgent => {}
    }
    init_tracing();
    for ignored in &args.ignored {
        tracing::warn!(argument = %ignored, "unknown argument ignored");
    }
    let dirs = app_dirs()?;
    dirs.create()?;
    let runtime = backend_runtime()?;
    match args.mode {
        LaunchMode::Gui => run_gui(dirs, runtime),
        LaunchMode::HeadlessAgent => run_headless(dirs, runtime),
        LaunchMode::Version | LaunchMode::Help => Ok(()),
    }
}

fn backend_runtime() -> std::io::Result<Runtime> {
    Builder::new_multi_thread()
        .worker_threads(BACKEND_THREADS)
        .thread_name("moorline-core")
        .enable_all()
        .build()
}

/// Logs to stderr; `RUST_LOG` picks the level (default: info for moorline crates).
fn init_tracing() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| {
        tracing_subscriber::EnvFilter::new("warn,moorline=info,moorline_app=info")
    });
    let _already_set = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .try_init();
}
