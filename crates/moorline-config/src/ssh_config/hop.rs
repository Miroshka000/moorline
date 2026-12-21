/// One hop of `ProxyJump`: `[user@]host[:port]` or `ssh://[user@]host[:port]`; IPv6 hosts in
/// brackets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Hop {
    pub(super) user: Option<String>,
    pub(super) host: String,
    pub(super) port: Option<u16>,
}

impl Hop {
    pub(super) fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let rest = text.strip_prefix("ssh://").unwrap_or(text);
        let rest = rest.strip_suffix('/').unwrap_or(rest);
        let (user, address) = match rest.rsplit_once('@') {
            Some((user, address)) => (Some(user), address),
            None => (None, rest),
        };
        let (host, port) = split_port(address)?;
        let valid = !host.is_empty() && user.is_none_or(|u| !u.is_empty());
        valid.then(|| Self {
            user: user.map(str::to_owned),
            host: host.to_owned(),
            port,
        })
    }

    /// No user or port of its own: the hop is the config's host of that name.
    pub(super) fn is_plain(&self) -> bool {
        self.user.is_none() && self.port.is_none()
    }

    /// As it would be written in a config: the label of a host made from an inline hop.
    pub(super) fn label(&self) -> String {
        let host = if self.host.contains(':') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        let user = self
            .user
            .as_ref()
            .map(|u| format!("{u}@"))
            .unwrap_or_default();
        let port = self.port.map(|p| format!(":{p}")).unwrap_or_default();
        format!("{user}{host}{port}")
    }
}

/// `host[:port]`, `[v6]:port`, or a bare IPv6 address (several colons, so no port);
/// `None` when the port is not a port.
fn split_port(address: &str) -> Option<(&str, Option<u16>)> {
    if let Some(inner) = address.strip_prefix('[') {
        let (host, after) = inner.split_once(']')?;
        let port = match after {
            "" => None,
            _ => Some(after.strip_prefix(':')?.parse().ok()?),
        };
        return Some((host, port));
    }
    match address.split_once(':') {
        Some((host, port)) if !port.contains(':') => Some((host, Some(port.parse().ok()?))),
        Some(_) | None => Some((address, None)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hop(user: Option<&str>, host: &str, port: Option<u16>) -> Hop {
        Hop {
            user: user.map(str::to_owned),
            host: host.to_owned(),
            port,
        }
    }

    #[test]
    fn parses_every_form() {
        for (text, expected) in [
            ("gw", hop(None, "gw", None)),
            ("ops@gw.corp:2200", hop(Some("ops"), "gw.corp", Some(2200))),
            ("ssh://ops@gw:22/", hop(Some("ops"), "gw", Some(22))),
            ("[2001:db8::1]:2222", hop(None, "2001:db8::1", Some(2222))),
            ("a@b@host", hop(Some("a@b"), "host", None)),
            (" 10.1.0.5 ", hop(None, "10.1.0.5", None)),
            ("ops@fe80::1", hop(Some("ops"), "fe80::1", None)),
        ] {
            assert_eq!(Hop::parse(text), Some(expected.clone()), "{text}");
            assert!(Hop::parse(&expected.label()).is_some());
        }
        assert_eq!(hop(Some("ops"), "::1", Some(22)).label(), "ops@[::1]:22");
    }

    #[test]
    fn refuses_what_is_not_a_hop() {
        for text in [
            "",
            "@host",
            "user@",
            "host:port",
            "host:99999",
            "[::1",
            "[::1]x",
        ] {
            assert_eq!(Hop::parse(text), None, "{text}");
        }
    }
}
