//! Moorline's folders on disk. The bridge token and the app path are written by `moorline-mcp`
//! (`AgentToken`, `write_app_path`), the one implementation of those files.

mod app_dirs;

pub use app_dirs::*;
