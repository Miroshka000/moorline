//! The agent bridge seen from the app: the socket `moorline-mcp` connects to (served by its
//! `IpcServer`), the token, and the handover from a headless instance to a starting window.

mod agent_bridge;

pub use agent_bridge::*;
