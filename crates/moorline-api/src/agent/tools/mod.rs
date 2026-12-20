//! Request and result types of the agent tools (one MCP tool per
//! [`ToolName`](crate::agent::ToolName)), one file per tool group.
//!
//! Every flag and list in a request has a default, so a model may leave it out.

mod audit;
mod docker;
mod exec;
mod forwards;
mod fs;
mod hosts;
mod limits;
mod system;
mod transfer;

pub use audit::*;
pub use docker::*;
pub use exec::*;
pub use forwards::*;
pub use fs::*;
pub use hosts::*;
pub use limits::*;
pub use system::*;
pub use transfer::*;
