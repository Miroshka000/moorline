//! Secret-looking values in tool results and audit records become [`REDACTED`], so they never
//! reach the model or the log. The patterns aim at precision: a false positive corrupts what the
//! model reads, so `fs_write` refuses content that still carries the marker.
//!
//! Secrets are found as byte spans of a text and then replaced. A piece of a longer text (a page
//! of a file, a chunk of a job's output) is searched together with the text around it
//! ([`redact_piece`]), so a value cut by the piece's edge, or by a cursor the model chose, is
//! hidden as a whole.

mod keys;
mod rules;
mod spans;
#[cfg(test)]
mod tests;
mod values;

pub use spans::*;

/// What replaces a secret.
pub const REDACTED: &str = "«redacted»";
