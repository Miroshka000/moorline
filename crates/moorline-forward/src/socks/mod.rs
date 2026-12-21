//! The SOCKS5 server side of `-D` (RFC 1928): no authentication, CONNECT only, IPv4, IPv6 and
//! domain targets. Names are not resolved here: the server resolves them, like `ssh -D`.

mod reply;
mod request;

pub(crate) use reply::*;
pub(crate) use request::*;

use std::time::Duration;

/// The protocol version byte of every SOCKS5 message.
const VERSION: u8 = 5;
/// `ATYP` of an IPv4 address (also used for the bound address in replies).
const ATYP_IPV4: u8 = 0x01;
const ATYP_DOMAIN: u8 = 0x03;
const ATYP_IPV6: u8 = 0x04;

/// A client gets this long for the greeting and the request; after that it is dropped, so a
/// silent connection does not hold a slot of the forward.
pub(crate) const SOCKS_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
