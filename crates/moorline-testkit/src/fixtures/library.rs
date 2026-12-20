use super::fixture_time;
use super::ids::*;
use crate::ssh_keys::{fake_ed25519_public_key, fake_private_key, fingerprint};
use moorline_api::agent::{AgentSettings, PermissionRule, RuleAction, RuleScope};
use moorline_api::forward::{ForwardKind, ForwardSpec};
use moorline_api::ids::ForwardId;
use moorline_api::model::{Host, Identity, IdentityKind, KnownHost, Snippet};
use moorline_api::secret::{Secret, SecretBytes};

/// The password behind the `ADMIN_PASSWORD` identity.
pub const ADMIN_PASSWORD_VALUE: &str = "correct horse battery staple";

/// An identity with the secret material the vault keeps for it.
#[derive(Debug, Clone)]
pub struct FixtureIdentity {
    pub identity: Identity,
    pub private_key: Option<SecretBytes>,
    pub secret: Option<Secret>,
}

pub(super) fn demo_identities() -> Vec<FixtureIdentity> {
    let identity = |id, label: &str, kind| Identity {
        id,
        label: label.to_owned(),
        kind,
        created_at: fixture_time(),
    };
    let deploy_public = fake_ed25519_public_key("deploy key", "deploy@moorline");
    vec![
        FixtureIdentity {
            identity: identity(
                DEPLOY_KEY,
                "deploy key",
                IdentityKind::StoredKey {
                    public_key: deploy_public,
                    has_passphrase: false,
                },
            ),
            private_key: Some(SecretBytes::new(
                fake_private_key("deploy key").into_bytes(),
            )),
            secret: None,
        },
        FixtureIdentity {
            identity: identity(ADMIN_PASSWORD, "admin password", IdentityKind::Password),
            private_key: None,
            secret: Some(Secret::new(ADMIN_PASSWORD_VALUE.to_owned())),
        },
        FixtureIdentity {
            identity: identity(
                AGENT_KEY,
                "YubiKey (ssh-agent)",
                IdentityKind::Agent {
                    fingerprint: fingerprint(&fake_ed25519_public_key("yubikey", "")),
                },
            ),
            private_key: None,
            secret: None,
        },
    ]
}

pub(super) fn demo_snippets() -> Vec<Snippet> {
    let snippet = |id, name: &str, body: &str, description: &str, tags: &[&str]| Snippet {
        id,
        name: name.to_owned(),
        body: body.to_owned(),
        description: description.to_owned(),
        tags: tags.iter().map(|t| (*t).to_owned()).collect(),
    };
    vec![
        snippet(
            DISK_USAGE,
            "Disk usage",
            "df -h {{path}}",
            "Free space on the disk holding a path",
            &["ops"],
        ),
        snippet(
            RESTART_NGINX,
            "Restart nginx",
            "sudo systemctl restart nginx",
            "",
            &["web"],
        ),
        snippet(
            TAIL_APP_LOG,
            "Tail app log",
            "tail -n {{lines}} /var/log/app.log",
            "Last lines of the application log",
            &["ops", "logs"],
        ),
    ]
}

pub(super) fn demo_forwards() -> Vec<(ForwardId, ForwardSpec)> {
    vec![
        (
            POSTGRES_TUNNEL,
            ForwardSpec {
                host: DB_1,
                kind: ForwardKind::Local {
                    bind_addr: "127.0.0.1".to_owned(),
                    bind_port: 15432,
                    target_host: "127.0.0.1".to_owned(),
                    target_port: 5432,
                },
                auto_start: true,
                label: Some("postgres".to_owned()),
                created_by: None,
                expires_at: None,
            },
        ),
        (
            STAGING_SOCKS,
            ForwardSpec {
                host: STAGING,
                kind: ForwardKind::Dynamic {
                    bind_addr: "127.0.0.1".to_owned(),
                    bind_port: 1080,
                },
                auto_start: false,
                label: Some("socks".to_owned()),
                created_by: None,
                expires_at: None,
            },
        ),
    ]
}

/// A deny, an allow and an ask rule, each with a different scope.
pub(super) fn demo_agent_settings() -> AgentSettings {
    let rule = |text: &str, action, scope| PermissionRule::parse(text, action, scope).ok();
    AgentSettings {
        rules: [
            rule("fs_read(/etc/shadow)", RuleAction::Deny, RuleScope::All),
            rule(
                "exec(systemctl status *)",
                RuleAction::Allow,
                RuleScope::Tag("prod".to_owned()),
            ),
            rule(
                "fs_write(/etc/nginx/*)",
                RuleAction::Ask,
                RuleScope::Group(PRODUCTION),
            ),
        ]
        .into_iter()
        .flatten()
        .collect(),
        ..AgentSettings::default()
    }
}

/// Every demo host but `staging` has a trusted key: connecting to `staging` asks about a new key.
pub(super) fn demo_known_hosts() -> Vec<KnownHost> {
    super::demo_hosts()
        .iter()
        .filter(|host| host.id != STAGING)
        .map(known_host_of)
        .collect()
}

/// The key the fake server of `host` presents, as a trusted entry.
pub fn known_host_of(host: &Host) -> KnownHost {
    let public_key = host_public_key(host);
    KnownHost {
        host: Some(host.id),
        endpoint: format!("{}:{}", host.address, host.port),
        key_type: "ssh-ed25519".to_owned(),
        fingerprint: fingerprint(&public_key).unwrap_or_default(),
        public_key,
        first_seen: fixture_time(),
    }
}

/// The public host key the fake server at `host`'s endpoint presents.
pub fn host_public_key(host: &Host) -> String {
    fake_ed25519_public_key(&format!("{}:{}", host.address, host.port), "")
}
