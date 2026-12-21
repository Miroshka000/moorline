//! The proxy part of the host editor.

use moorline_api::ids::IdentityId;
use moorline_api::model::{ProxyServer, ProxySpec};

/// How the host is reached: directly, through SOCKS5 or HTTP, or a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProxyType {
    #[default]
    None,
    Socks5,
    Http,
    Command,
}

impl ProxyType {
    /// Every type, in the order the editor offers them.
    pub const ALL: [ProxyType; 4] = [Self::None, Self::Socks5, Self::Http, Self::Command];

    /// SOCKS5 and HTTP have an address, a port and an optional login.
    pub fn is_server(self) -> bool {
        matches!(self, Self::Socks5 | Self::Http)
    }
}

/// A proxy field the user has to fix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProxyProblem {
    AddressMissing,
    Port,
    CommandMissing,
}

/// The proxy fields as typed. The password is a `Password` identity (`identity`); a new one is
/// created by the editor before the form is applied.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProxyForm {
    pub kind: ProxyType,
    pub address: String,
    pub port: String,
    pub username: String,
    pub identity: Option<IdentityId>,
    pub command: String,
}

impl ProxyForm {
    /// The fields of a saved proxy; empty for `None`.
    pub fn from_spec(spec: Option<&ProxySpec>) -> Self {
        let server = |kind, server: &ProxyServer| Self {
            kind,
            address: server.address.clone(),
            port: server.port.to_string(),
            username: server.username.clone().unwrap_or_default(),
            identity: server.identity,
            command: String::new(),
        };
        match spec {
            None => Self::default(),
            Some(ProxySpec::Socks5(s)) => server(ProxyType::Socks5, s),
            Some(ProxySpec::Http(s)) => server(ProxyType::Http, s),
            Some(ProxySpec::Command { command }) => Self {
                kind: ProxyType::Command,
                command: command.clone(),
                ..Self::default()
            },
        }
    }

    /// The spec, `None` for no proxy.
    pub fn to_spec(&self) -> Result<Option<ProxySpec>, ProxyProblem> {
        match self.kind {
            ProxyType::None => Ok(None),
            ProxyType::Command => {
                let command = self.command.trim();
                if command.is_empty() {
                    return Err(ProxyProblem::CommandMissing);
                }
                Ok(Some(ProxySpec::Command {
                    command: command.to_owned(),
                }))
            }
            ProxyType::Socks5 | ProxyType::Http => {
                let server = self.server()?;
                Ok(Some(if self.kind == ProxyType::Socks5 {
                    ProxySpec::Socks5(server)
                } else {
                    ProxySpec::Http(server)
                }))
            }
        }
    }

    fn server(&self) -> Result<ProxyServer, ProxyProblem> {
        let address = self.address.trim();
        if address.is_empty() || address.contains(char::is_whitespace) {
            return Err(ProxyProblem::AddressMissing);
        }
        let port = self
            .port
            .trim()
            .parse::<u16>()
            .ok()
            .filter(|p| *p != 0)
            .ok_or(ProxyProblem::Port)?;
        let username = self.username.trim();
        Ok(ProxyServer {
            address: address.to_owned(),
            port,
            username: (!username.is_empty()).then(|| username.to_owned()),
            identity: self.identity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_socks_proxy_round_trips_with_its_password_identity() {
        let identity = IdentityId::new();
        let spec = ProxySpec::Socks5(ProxyServer {
            address: "proxy.corp".into(),
            port: 1080,
            username: Some("me".into()),
            identity: Some(identity),
        });
        let form = ProxyForm::from_spec(Some(&spec));
        assert_eq!(form.kind, ProxyType::Socks5);
        assert_eq!(form.to_spec().unwrap(), Some(spec));
    }

    #[test]
    fn a_proxy_command_needs_a_command() {
        let mut form = ProxyForm {
            kind: ProxyType::Command,
            ..ProxyForm::default()
        };
        assert_eq!(form.to_spec(), Err(ProxyProblem::CommandMissing));
        form.command = "ssh -W %h:%p gw".into();
        assert_eq!(
            form.to_spec().unwrap(),
            Some(ProxySpec::Command {
                command: "ssh -W %h:%p gw".into()
            })
        );
    }

    #[test]
    fn server_fields_are_checked() {
        let mut form = ProxyForm {
            kind: ProxyType::Http,
            address: "proxy".into(),
            port: "0".into(),
            ..ProxyForm::default()
        };
        assert_eq!(form.to_spec(), Err(ProxyProblem::Port));
        form.port = "3128".into();
        form.address = " ".into();
        assert_eq!(form.to_spec(), Err(ProxyProblem::AddressMissing));
        assert_eq!(ProxyForm::default().to_spec(), Ok(None));
    }
}
