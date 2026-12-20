//! Permission rules in Claude Code's style: `tool` or `tool(pattern)`, e.g.
//! `exec(systemctl status *)`, `fs_write(/etc/nginx/*)`, `transfer(C:/Users/me/share/*)`.
//!
//! A pattern is a glob over the call's subject (see [`CallPart`](crate::agent::CallPart)): `*`
//! matches any run of characters including `/` and spaces, `?` one character, `\` makes the next
//! one literal. `exec` subjects are compared with runs of spaces and tabs collapsed
//! ([`normalize_command`]).
//! - An allow pattern with wildcards on `exec` matches only simple commands (see
//!   [`is_simple_command`]), so `exec(ls *)` never allows `ls; rm -rf ~`. A pattern without
//!   wildcards (an exact grant) matches that one command text. A rule without a pattern covers
//!   the whole tool.
//! - An allow pattern never matches a path subject that still has a `..` segment.
//! - Deny and ask patterns on `exec` are a convenience, not a boundary: a command can always be
//!   rephrased. Bound free-form commands with modes instead.
//! - On local paths deny and ask patterns ignore case; allow patterns match exactly.

mod command;
mod glob;
mod rule;
#[cfg(test)]
mod tests;

pub use command::*;
pub use glob::*;
pub use rule::*;
