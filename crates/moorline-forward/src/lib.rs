//! moorline-forward: [`SshForwardManager`], the `ForwardManager` of Moorline.
//!
//! - `-L` (local): a listener on this machine; each connection becomes a `direct-tcpip` channel.
//! - `-R` (remote): a `tcpip-forward` listener on the server; each connection it sends back is
//!   connected to the target from this machine.
//! - `-D` (dynamic): a SOCKS5 server on this machine (CONNECT only, no authentication,
//!   IPv4/IPv6/domain targets), each request becomes a `direct-tcpip` channel.
//!
//! Every forward holds a lease on its session, counts its connections and bytes, closes itself at
//! `expires_at` and follows its session through reconnects (`-R` is requested again). Saved
//! forwards with `auto_start` start when their host comes online.

mod deps;
mod error;
mod local;
mod manager;
mod relay;
mod remote;
mod session;
mod socks;
mod spec;
#[cfg(test)]
mod tests;

pub use deps::ForwardDeps;
pub use manager::SshForwardManager;
