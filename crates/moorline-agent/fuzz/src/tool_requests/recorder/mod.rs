//! Recording wrappers around the testkit's backends: every call the agent makes goes into one
//! log, with the host it lands on, before it is passed on. Transfers that touch this machine are
//! logged and never started, so a policy hole cannot make the fuzzer write local files.

mod file;
mod files;
mod forwards;
mod log;
mod sessions;
mod touch;
mod transfers;

pub use files::*;
pub use forwards::*;
pub use log::*;
pub use sessions::*;
pub use touch::*;
pub use transfers::*;
