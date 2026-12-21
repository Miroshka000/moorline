use super::Listen;
use crate::error::ForwardError;
use moorline_api::forward::ForwardKind;

/// Longest host name or address a spec may carry (a DNS name has at most 253 bytes).
const MAX_HOST_BYTES: usize = 255;

/// Where the connections of a forward go: a host as the far side resolves it, and a port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Target {
    /// A name, or an IP address without brackets.
    pub(crate) host: String,
    pub(crate) port: u16,
}

/// A checked [`ForwardKind`] in the form the runners use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Plan {
    /// `-L`: listen here, open `direct-tcpip` to `target`.
    Local { listen: Listen, target: Target },
    /// `-D`: listen here, SOCKS5 names the target of each connection.
    Dynamic { listen: Listen },
    /// `-R`: the server listens on `bind_addr:bind_port`; connections go to `target` from here.
    Remote {
        bind_addr: String,
        bind_port: u16,
        target: Target,
    },
}

impl Plan {
    pub(crate) fn new(kind: &ForwardKind) -> Result<Self, ForwardError> {
        Ok(match kind {
            ForwardKind::Local {
                bind_addr,
                bind_port,
                target_host,
                target_port,
            } => Plan::Local {
                listen: Listen::parse(bind_addr, *bind_port)?,
                target: Target::new(target_host, *target_port)?,
            },
            ForwardKind::Dynamic {
                bind_addr,
                bind_port,
            } => Plan::Dynamic {
                listen: Listen::parse(bind_addr, *bind_port)?,
            },
            ForwardKind::Remote {
                bind_addr,
                bind_port,
                target_host,
                target_port,
            } => Plan::Remote {
                bind_addr: server_bind_addr(bind_addr)?,
                bind_port: *bind_port,
                target: Target::new(target_host, *target_port)?,
            },
        })
    }
}

impl Target {
    fn new(host: &str, port: u16) -> Result<Self, ForwardError> {
        if port == 0 {
            return Err(invalid("the target port must not be 0".to_owned()));
        }
        let host = unbracket(host);
        check_host("target host", host)?;
        Ok(Self {
            host: host.to_owned(),
            port,
        })
    }
}

/// The server resolves a `-R` bind address itself (`""` and `*` mean every interface, as far
/// as its `GatewayPorts` allows), so only its shape is checked here.
fn server_bind_addr(addr: &str) -> Result<String, ForwardError> {
    if addr.is_empty() {
        return Ok(String::new());
    }
    let addr = unbracket(addr);
    check_host("bind address", addr)?;
    Ok(addr.to_owned())
}

fn check_host(what: &str, host: &str) -> Result<(), ForwardError> {
    if host.is_empty() {
        return Err(invalid(format!("the {what} is empty")));
    }
    if host.len() > MAX_HOST_BYTES {
        return Err(invalid(format!(
            "the {what} is longer than {MAX_HOST_BYTES} bytes"
        )));
    }
    if host.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(invalid(format!(
            "the {what} {host:?} contains spaces or control characters"
        )));
    }
    Ok(())
}

/// `[::1]` → `::1`: a bracketed IPv6 literal as resolvers and `getaddrinfo` take it.
pub(crate) fn unbracket(host: &str) -> &str {
    host.strip_prefix('[')
        .and_then(|inner| inner.strip_suffix(']'))
        .unwrap_or(host)
}

fn invalid(message: String) -> ForwardError {
    ForwardError::Invalid(message)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local(bind_addr: &str, target_host: &str, target_port: u16) -> ForwardKind {
        ForwardKind::Local {
            bind_addr: bind_addr.into(),
            bind_port: 8080,
            target_host: target_host.into(),
            target_port,
        }
    }

    #[test]
    fn local_and_dynamic_plans_listen_where_the_bind_address_says() {
        let Plan::Local { listen, .. } = Plan::new(&local("localhost", "db", 5432)).unwrap() else {
            panic!("a local plan")
        };
        assert_eq!(listen, Listen::Loopback(8080));
        let dynamic = ForwardKind::Dynamic {
            bind_addr: "*".into(),
            bind_port: 1080,
        };
        assert_eq!(
            Plan::new(&dynamic).unwrap(),
            Plan::Dynamic {
                listen: Listen::Any(1080)
            }
        );
        let error = Plan::new(&local("example.com", "db", 5432)).unwrap_err();
        assert!(matches!(error, ForwardError::Invalid(_)));
    }

    #[test]
    fn targets_keep_names_and_drop_ipv6_brackets() {
        let Plan::Local { target, .. } = Plan::new(&local("127.0.0.1", "[::1]", 22)).unwrap()
        else {
            panic!("a local plan")
        };
        assert_eq!(target.host, "::1");
        let Plan::Local { target, .. } =
            Plan::new(&local("127.0.0.1", "db.internal", 5432)).unwrap()
        else {
            panic!("a local plan")
        };
        assert_eq!(
            target,
            Target {
                host: "db.internal".into(),
                port: 5432
            }
        );
    }

    #[test]
    fn bad_targets_are_invalid() {
        let long = "a".repeat(MAX_HOST_BYTES + 1);
        for (host, port) in [
            ("db", 0),
            ("", 5432),
            ("[]", 5432),
            ("db host", 5432),
            ("db\n", 5432),
            ("db\u{0}", 5432),
            (long.as_str(), 5432),
        ] {
            let error = Plan::new(&local("127.0.0.1", host, port)).unwrap_err();
            assert!(matches!(error, ForwardError::Invalid(_)), "{host:?}:{port}");
        }
    }

    #[test]
    fn remote_bind_addresses_go_to_the_server_as_written() {
        let remote = |bind_addr: &str| ForwardKind::Remote {
            bind_addr: bind_addr.into(),
            bind_port: 0,
            target_host: "localhost".into(),
            target_port: 3000,
        };
        for (addr, sent) in [
            ("", ""),
            ("*", "*"),
            ("localhost", "localhost"),
            ("[::1]", "::1"),
            ("10.0.0.5", "10.0.0.5"),
        ] {
            let Plan::Remote { bind_addr, .. } = Plan::new(&remote(addr)).unwrap() else {
                panic!("a remote plan")
            };
            assert_eq!(bind_addr, sent, "{addr}");
        }
        // `[]` is not a way to write "every interface".
        for addr in ["bad addr", "[]"] {
            assert!(Plan::new(&remote(addr)).is_err(), "{addr}");
        }
    }
}
