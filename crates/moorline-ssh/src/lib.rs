//! moorline-ssh: [`SshSessionManager`], the `moorline_api::ssh::SessionManager` on russh.
//!
//! - Connect: jump chains, SOCKS5 / HTTP CONNECT / ProxyCommand in front of the first hop, host
//!   keys checked through `KnownHosts` (by `HostId`) and `Interaction`, auth in the order host
//!   identity → system agent → default keys → password → keyboard-interactive.
//! - Sessions: leases with idle disconnect, TCP keepalive plus SSH keepalive with an idle timeout
//!   of 2.5 intervals, reconnect under the same `SessionId` with jittered backoff.
//! - Channels: shells, exec (scripts run by `/bin/sh` from base64, never parsed by the login
//!   shell), streams whose kill stops the whole process group, direct-tcpip, subsystems and
//!   remote forwards.
//! - Agent forwarding for shells, served here: keys from the vault or the system agent, every
//!   signature confirmed through `Interaction` when `AgentSettings` asks for it.

mod agent_forward;
mod auth;
mod channels;
mod client;
mod connect;
mod error;
mod exec;
mod keys;
mod manager;
mod options;
mod shell;
mod sync;
mod system_agent;

pub use manager::SshSessionManager;
pub use options::{ReconnectPolicy, SshDeps, SshOptions, SystemAgent};
