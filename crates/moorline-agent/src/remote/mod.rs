//! Paths on a host as the policy sees them: after SFTP `realpath`, with the content of the
//! folders a call copies, removes or moves.

mod real_path;
mod walk;

pub use real_path::*;
pub use walk::*;
