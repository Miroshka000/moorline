//! [`PtyShells`]: terminals on this machine through portable-pty (ConPTY on Windows), handing
//! out the same `ShellHandle` as an SSH shell, with `session = None`.

mod command;
mod command_line;
mod pumps;
mod session;
mod spawner;

pub use spawner::PtyShells;
