//! Permission rules in Claude Code's style: `tool` or `tool(pattern)`, e.g.
//! `exec(systemctl status *)`, `fs_write(/etc/nginx/*)`, `transfer(C:/Users/me/share/*)`.
//!
//! A pattern is a glob over the call's subject (a [`RuleSubject`]): `*` matches any run of
//! characters including `/` and spaces, `?` one character, `\` makes the next one literal.
//! - Commands are compared with runs of spaces and tabs collapsed ([`normalize_command`]); an
//!   allow pattern with wildcards matches only simple commands ([`is_simple_command`]), so
//!   `exec(ls *)` never allows `ls; rm -rf ~`. A pattern without wildcards (an exact grant)
//!   matches that one command text.
//! - Paths are compared after dropping `.` and `..` segments, so `/etc/x/../shadow` is
//!   `/etc/shadow` for every rule; a path that climbs above its root matches no allow rule.
//! - Deny and ask patterns on `exec` are a convenience, not a boundary: a command can always be
//!   rephrased. Bound free-form commands with modes instead.
//! - On local paths deny and ask patterns ignore case; allow patterns match exactly.
//! - A rule without a pattern covers the whole tool.

mod command;
mod glob;
mod rule;
mod subject;
#[cfg(test)]
mod tests;

pub use command::*;
pub use glob::*;
pub use rule::*;
pub use subject::*;
