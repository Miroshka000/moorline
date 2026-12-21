//! The "new forward" form as plain text fields, and turning it into a `ForwardSpec`.

use moorline_api::forward::{ForwardKind, ForwardSpec};
use moorline_api::ids::HostId;

/// `-L`, `-R` or `-D`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ForwardType {
    #[default]
    Local,
    Remote,
    Dynamic,
}

impl ForwardType {
    /// Every type, in the order the form offers them.
    pub const ALL: [ForwardType; 3] = [Self::Local, Self::Remote, Self::Dynamic];

    /// Local and remote forwards lead to a target; SOCKS does not.
    pub fn needs_target(self) -> bool {
        !matches!(self, Self::Dynamic)
    }
}

/// Which field is wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForwardField {
    Host,
    BindAddr,
    BindPort,
    TargetHost,
    TargetPort,
}

/// What the user typed.
#[derive(Debug, Clone, Default)]
pub struct ForwardForm {
    pub host: Option<HostId>,
    pub kind: ForwardType,
    pub bind_addr: String,
    pub bind_port: String,
    pub target_host: String,
    pub target_port: String,
    pub label: String,
    pub auto_start: bool,
}

/// The loopback address forwards listen on unless the user says otherwise.
pub const DEFAULT_BIND_ADDR: &str = "127.0.0.1";

/// A port; `allow_zero` lets the system pick one (only for the listening side).
fn port(text: &str, allow_zero: bool) -> Option<u16> {
    let port: u16 = text.trim().parse().ok()?;
    (port != 0 || allow_zero).then_some(port)
}

/// A host name or address: non-empty, one word.
fn address(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty() && !text.contains(char::is_whitespace)).then(|| text.to_owned())
}

impl ForwardForm {
    /// The spec to save or open, or every field that is wrong.
    pub fn to_spec(&self) -> Result<ForwardSpec, Vec<ForwardField>> {
        let mut errors = Vec::new();
        let host = checked(self.host, ForwardField::Host, &mut errors);
        let bind_addr = checked(self.bind_address(), ForwardField::BindAddr, &mut errors);
        let bind_port = checked(
            port(&self.bind_port, true),
            ForwardField::BindPort,
            &mut errors,
        );
        let target = self.kind.needs_target().then(|| {
            let target_host = address(&self.target_host);
            let target_host = checked(target_host, ForwardField::TargetHost, &mut errors);
            let target_port = port(&self.target_port, false);
            let target_port = checked(target_port, ForwardField::TargetPort, &mut errors);
            target_host.zip(target_port)
        });
        let (Some(host), Some(bind_addr), Some(bind_port), true) =
            (host, bind_addr, bind_port, errors.is_empty())
        else {
            return Err(errors);
        };
        let label = self.label.trim();
        Ok(ForwardSpec {
            host,
            kind: self.kind(bind_addr, bind_port, target.flatten()),
            auto_start: self.auto_start,
            label: (!label.is_empty()).then(|| label.to_owned()),
            created_by: None,
            expires_at: None,
        })
    }

    /// The listen address: loopback unless the user typed one.
    fn bind_address(&self) -> Option<String> {
        if self.bind_addr.trim().is_empty() {
            Some(DEFAULT_BIND_ADDR.to_owned())
        } else {
            address(&self.bind_addr)
        }
    }

    fn kind(
        &self,
        bind_addr: String,
        bind_port: u16,
        target: Option<(String, u16)>,
    ) -> ForwardKind {
        match (self.kind, target) {
            (ForwardType::Local, Some((target_host, target_port))) => ForwardKind::Local {
                bind_addr,
                bind_port,
                target_host,
                target_port,
            },
            (ForwardType::Remote, Some((target_host, target_port))) => ForwardKind::Remote {
                bind_addr,
                bind_port,
                target_host,
                target_port,
            },
            _ => ForwardKind::Dynamic {
                bind_addr,
                bind_port,
            },
        }
    }
}

/// `value`, noting `field` as wrong when there is none.
fn checked<T>(value: Option<T>, field: ForwardField, errors: &mut Vec<ForwardField>) -> Option<T> {
    if value.is_none() {
        errors.push(field);
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(kind: ForwardType) -> ForwardForm {
        ForwardForm {
            host: Some(HostId::new()),
            kind,
            bind_addr: String::new(),
            bind_port: "15432".into(),
            target_host: "db.internal".into(),
            target_port: "5432".into(),
            label: " postgres ".into(),
            auto_start: true,
        }
    }

    #[test]
    fn a_local_forward_listens_on_loopback_by_default() {
        let spec = form(ForwardType::Local).to_spec().unwrap();
        assert_eq!(
            spec.kind,
            ForwardKind::Local {
                bind_addr: DEFAULT_BIND_ADDR.into(),
                bind_port: 15432,
                target_host: "db.internal".into(),
                target_port: 5432,
            }
        );
        assert_eq!(spec.label.as_deref(), Some("postgres"));
        assert!(spec.auto_start && spec.created_by.is_none());
    }

    #[test]
    fn a_socks_forward_ignores_the_target_fields() {
        let mut socks = form(ForwardType::Dynamic);
        socks.target_host = "not used".into();
        socks.target_port = "x".into();
        socks.bind_port = "0".into();
        let spec = socks.to_spec().unwrap();
        assert!(matches!(
            spec.kind,
            ForwardKind::Dynamic { bind_port: 0, .. }
        ));
    }

    #[test]
    fn every_wrong_field_is_reported() {
        let mut bad = form(ForwardType::Remote);
        bad.host = None;
        bad.bind_addr = "two words".into();
        bad.bind_port = "70000".into();
        bad.target_host = " ".into();
        bad.target_port = "0".into();
        assert_eq!(
            bad.to_spec().unwrap_err(),
            [
                ForwardField::Host,
                ForwardField::BindAddr,
                ForwardField::BindPort,
                ForwardField::TargetHost,
                ForwardField::TargetPort
            ]
        );
    }
}
