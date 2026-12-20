//! Files on this machine (the user's PC) as the policy sees them: canonical paths, their
//! [`LocalPathKind`](moorline_api::agent::LocalPathKind) and the content of copied folders.
//! Which paths are sensitive is decided by `agent::evaluate`, not here.

mod canonical;
mod moorline_dirs;
mod special;
#[cfg(test)]
mod tests;
mod walk;
mod windows_path;

pub use canonical::*;
pub use moorline_dirs::*;
pub use special::new_local_path;
pub use walk::*;
