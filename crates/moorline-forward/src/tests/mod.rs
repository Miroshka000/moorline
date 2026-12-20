//! The manager on the testkit's fake core: sessions without a network, `direct-tcpip`
//! channels that echo, and remote forwards fed by the fake's test hook. The same behaviour
//! against real SSH servers is in `tests/e2e`.

mod autostart;
mod conformance;
mod harness;
mod lifecycle;
mod recording;
mod remote;
mod socks;
