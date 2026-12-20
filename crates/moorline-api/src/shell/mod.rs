//! Building remote shell commands safely.
//!
//! SSH `exec` hands one string to the remote login shell. Every value that comes from an agent
//! or from a stored field reaches that string only through this module: identifiers pass a
//! validator (so they can neither start an option nor carry shell syntax) and every word is
//! quoted with [`quote_posix`]. Prefer SFTP for reading files and logs, and do grep/tail here.
//!
//! Quoting assumes a POSIX-style login shell (sh, bash, zsh, dash, ksh, fish). For hosts whose
//! login shell is csh/tcsh or PowerShell, `moorline-ssh` runs the command as `sh -c '<quoted>'`.

#[cfg(test)]
mod corpus;
mod quote;
mod validate;

pub use quote::*;
pub use validate::*;

use crate::KError;

fn invalid(what: &str, problem: &str) -> KError {
    KError::Invalid(format!("{what} {problem}"))
}
