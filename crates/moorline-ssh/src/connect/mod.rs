//! Setting up connections: jump chains, proxies, TCP with keepalive, the idle watchdog, russh
//! settings, and the connect clock that ignores time spent waiting for the user.

mod chain;
mod clock;
mod config;
mod connection;
mod establish;
mod http_connect;
mod proxy;
mod proxy_command;
mod proxy_line;
mod socks5;
mod tcp;
mod watch;

pub(crate) use clock::ConnectClock;
pub(crate) use connection::Connection;
pub(crate) use establish::{Establish, Established, establish};
