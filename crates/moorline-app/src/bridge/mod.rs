//! The agent bridge seen from the app: the socket `moorline-mcp` connects to (served by its
//! `IpcServer`), the token, the handover from a headless instance to a starting window, and the
//! turn of windows: one serves agents, the next takes over when it closes.

mod agent_bridge;
mod bridge_control;
mod bridge_turn;
mod pause;

pub use agent_bridge::*;
pub use bridge_control::*;
pub use bridge_turn::*;
