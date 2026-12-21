use crate::error::ForwardError;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

/// Where a `-L` / `-D` forward listens on this machine, as `ssh -L` reads the bind address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Listen {
    /// `""` or `*`: every interface, IPv4 and IPv6.
    Any(u16),
    /// `localhost`: `127.0.0.1` and `::1`.
    Loopback(u16),
    /// One IP address as written (IPv6 with or without brackets).
    Exact(SocketAddr),
}

impl Listen {
    pub(crate) fn parse(addr: &str, port: u16) -> Result<Self, ForwardError> {
        Ok(match addr {
            "" | "*" => Self::Any(port),
            _ if addr.eq_ignore_ascii_case("localhost") => Self::Loopback(port),
            _ => {
                let ip: IpAddr = super::unbracket(addr).parse().map_err(|_| {
                    ForwardError::Invalid(format!(
                        "bind address {addr:?} is not an IP address, localhost or *"
                    ))
                })?;
                Self::Exact(SocketAddr::new(ip, port))
            }
        })
    }

    /// The address named in errors: the IPv4 side of `localhost`, `[::]` for every interface.
    pub(crate) fn primary(self) -> SocketAddr {
        match self {
            Self::Any(port) => SocketAddr::new(IpAddr::V6(Ipv6Addr::UNSPECIFIED), port),
            Self::Loopback(port) => SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port),
            Self::Exact(addr) => addr,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bind_addresses_follow_ssh() {
        let exact = |ip: IpAddr| Listen::Exact(SocketAddr::new(ip, 8080));
        let cases = [
            ("127.0.0.1", exact(IpAddr::V4(Ipv4Addr::LOCALHOST))),
            ("0.0.0.0", exact(IpAddr::V4(Ipv4Addr::UNSPECIFIED))),
            ("::1", exact(IpAddr::V6(Ipv6Addr::LOCALHOST))),
            ("[::1]", exact(IpAddr::V6(Ipv6Addr::LOCALHOST))),
            ("localhost", Listen::Loopback(8080)),
            ("LocalHost", Listen::Loopback(8080)),
            ("", Listen::Any(8080)),
            ("*", Listen::Any(8080)),
        ];
        for (addr, listen) in cases {
            assert_eq!(Listen::parse(addr, 8080).unwrap(), listen, "{addr}");
        }
        for addr in ["example.com", "127.0.0.1 ", "[::1", "999.1.1.1"] {
            let error = Listen::parse(addr, 8080).unwrap_err();
            assert!(matches!(error, ForwardError::Invalid(_)), "{addr}");
        }
    }
}
