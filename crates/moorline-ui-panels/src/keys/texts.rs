//! What the key manager writes about identities.

use super::import::KeyImportError;
use super::key_file::{self, KeyFileError};
use moorline_api::ids::IdentityId;
use moorline_api::model::{Host, IdentityKind, ProxySpec};
use rust_i18n::t;

/// Short text for the kind of an identity: `ssh-ed25519`, `Password`, `Key file`.
pub(super) fn kind_text(kind: &IdentityKind) -> String {
    let key_type = |line: &str| {
        line.split_whitespace()
            .next()
            .unwrap_or_default()
            .to_owned()
    };
    match kind {
        IdentityKind::StoredKey {
            public_key,
            has_passphrase: true,
        } => t!("keys.with_passphrase", kind = key_type(public_key)).into_owned(),
        IdentityKind::StoredKey { public_key, .. } => key_type(public_key),
        IdentityKind::KeyFile { .. } => t!("keys.kind_file").into_owned(),
        IdentityKind::Password => t!("keys.kind_password").into_owned(),
        IdentityKind::Agent { .. } => t!("keys.kind_agent").into_owned(),
        IdentityKind::Certificate { public_key, .. } => {
            t!("keys.with_certificate", kind = key_type(public_key)).into_owned()
        }
    }
}

/// What tells an identity from another one: the fingerprint of its public key or of the agent key
/// it pins, or the file it is in. A password has nothing to show.
pub(super) fn proof_text(kind: &IdentityKind) -> Option<String> {
    match kind {
        IdentityKind::StoredKey { public_key, .. }
        | IdentityKind::Certificate { public_key, .. } => key_file::fingerprint(public_key),
        IdentityKind::Agent { fingerprint } => fingerprint.clone(),
        IdentityKind::KeyFile { path, .. } => Some(path.clone()),
        IdentityKind::Password => None,
    }
}

/// Why a key file was refused, for the notice line.
pub(super) fn import_error_text(error: &KeyImportError) -> String {
    match error {
        KeyImportError::Read(detail) => t!("keys.read_failed", detail = detail).into_owned(),
        KeyImportError::Key(KeyFileError::NotAKey) => t!("keys.not_a_key").into_owned(),
        KeyImportError::Key(KeyFileError::Damaged) => t!("keys.damaged").into_owned(),
        KeyImportError::NoPublicKey => t!("keys.no_public_key").into_owned(),
    }
}

/// The password identity of a host's SOCKS5 or HTTP proxy.
pub(crate) fn proxy_identity(host: &Host) -> Option<IdentityId> {
    match &host.proxy {
        Some(ProxySpec::Socks5(server) | ProxySpec::Http(server)) => server.identity,
        Some(ProxySpec::Command { .. }) | None => None,
    }
}

/// Whether `host` logs in with `identity` or uses it as its proxy password.
pub(crate) fn host_uses_identity(host: &Host, identity: IdentityId) -> bool {
    host.identity == Some(identity) || proxy_identity(host) == Some(identity)
}

/// `~/.ssh/id_ed25519`, the usual key to import (not checked here: no disk access on the UI
/// thread; a missing file is reported on import).
pub(super) fn default_key_path() -> String {
    dirs::home_dir()
        .map(|home| {
            home.join(".ssh")
                .join("id_ed25519")
                .to_string_lossy()
                .into_owned()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_read_short() {
        rust_i18n::set_locale("en");
        let stored = IdentityKind::StoredKey {
            public_key: "ssh-ed25519 AAAA me".into(),
            has_passphrase: false,
        };
        assert_eq!(kind_text(&stored), "ssh-ed25519");
        let protected = IdentityKind::StoredKey {
            public_key: "ssh-rsa AAAA".into(),
            has_passphrase: true,
        };
        assert!(kind_text(&protected).starts_with("ssh-rsa"));
        assert_eq!(proof_text(&IdentityKind::Password), None);
    }
}
