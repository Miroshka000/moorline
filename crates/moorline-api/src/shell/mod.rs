//! Building remote shell commands safely.
//!
//! SSH `exec` hands one string to the remote login shell. Every value that comes from an agent
//! or from a stored field reaches that string only through this module: identifiers and paths
//! arrive as validated types ([`SystemdUnit`], [`DockerName`], [`ImageRef`], [`EnvName`],
//! [`Since`], [`RemotePath`]) that cannot start an option or carry shell syntax, and every word
//! is quoted with [`quote_posix`]. Prefer SFTP for reading files and logs, and do grep/tail here.
//!
//! Quoted words read the same in sh, bash, dash, zsh, ksh, fish and csh/tcsh: inside the quotes
//! there is never a `'` or a `\` ([`quote_posix`]). Only a line break inside a word differs
//! (csh/tcsh refuse it); just free text such as a script can carry one, so `moorline-ssh` never
//! lets a login shell read a script: it starts `/bin/sh` with the script base64-encoded, e.g.
//! `/bin/sh -c 'eval "$(echo <base64> | base64 -d)"'`. Windows hosts (cmd, PowerShell) read
//! quotes differently: there `moorline-ssh` refuses to build commands (`KError::Unsupported`).

mod checks;
mod quote;
mod validated;

pub use quote::*;
pub use validated::*;

use crate::KError;

fn invalid(what: &str, problem: &str) -> KError {
    KError::Invalid(format!("{what} {problem}"))
}
