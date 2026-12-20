//! How `exec` is classed (ARCHITECTURE §5): `sudo` and danger patterns are Dangerous, commands
//! from the read-only allowlist are Read, anything else Exec. Structured tools take their class
//! from their `class()` methods in `moorline-api`, and the decision is always
//! `moorline_api::agent::evaluate`'s. This is classification, not a boundary: the host's mode
//! bounds what free-form commands may do.

mod args;
mod danger;
mod danger_args;
mod exec_class;
mod read_only;
mod read_only_specs;
mod read_only_tools;

pub use exec_class::*;
