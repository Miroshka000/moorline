//! Permission rules in Claude Code's style: `tool` or `tool(pattern)`, e.g.
//! `exec(systemctl status *)`, `fs_write(/etc/nginx/*)`, `transfer(C:/Users/me/share/*)`.
//!
//! A pattern is a glob over the call's subject (a [`RuleSubject`]): `*` matches any run of
//! characters including `/` and spaces, `?` one character, `\` makes the next one literal.
//! - Deny and ask rules see the loose subject: commands with runs of spaces and tabs collapsed
//!   ([`normalize_command`]); paths with `\` read as `/`, `.` and `..` resolved (`..` stops at
//!   the root, so `/../etc/shadow` is `/etc/shadow`) and letters compared without case.
//! - Allow rules and grants see the exact subject and match narrowly: a pattern with wildcards
//!   matches only a simple command ([`is_simple_command`]), so `exec(ls *)` never allows
//!   `ls; rm -rf ~`, and only a path without `\`. A pattern without wildcards (an exact grant)
//!   matches that one command or path as written.
//! - Deny and ask rules on `fs_read` and `fs_write` also cover the other file tools that read or
//!   change the same path (`fs_list`, `fs_op`, both ends of `transfer`, `logs` of a file); allow
//!   rules cover only their own tool.
//! - Deny and ask patterns on `exec` are a convenience, not a boundary: a command can always be
//!   rephrased. Bound free-form commands with modes instead.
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
