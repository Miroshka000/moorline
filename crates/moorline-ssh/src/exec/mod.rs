//! Commands: the `/bin/sh` wrapper, one-shot `exec`, `exec_stream`, process-group kill and the
//! platform probe.

mod output;
mod probe;
mod process;
mod run;
mod script;
mod stream;

pub(crate) use output::exit_code;
pub(crate) use probe::{Probe, os_from_banner, probe};
pub(crate) use run::{Started, exec};
pub(crate) use script::{Setup, command_line};
pub(crate) use stream::exec_stream;
