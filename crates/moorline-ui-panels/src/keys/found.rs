//! Private keys that lie in the user's `.ssh` folder and are not in the vault yet.

use super::import;
use super::key_file;
use moorline_api::model::{Identity, IdentityKind};
use std::path::Path;

/// Files looked at in the folder at most; a `.ssh` folder holds a few dozen.
const MAX_FILES: usize = 256;

/// A private key file that one click adds to the vault.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct FoundKey {
    pub path: String,
    /// The file's name, which the key gets in the vault.
    pub name: String,
    /// What the key is without its private half, as the vault will list it.
    pub kind: IdentityKind,
}

/// The private keys in `dir` by name; none when there is no such folder. A file counts by what is
/// in it, not by its name. The private halves are read and dropped at once. Blocking.
pub(super) fn keys_in(dir: &Path) -> Vec<FoundKey> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut keys: Vec<FoundKey> = entries
        .flatten()
        .take(MAX_FILES)
        .filter(|entry| entry.path().is_file())
        .filter_map(|entry| {
            let path = entry.path().to_string_lossy().into_owned();
            // Anything that is not a key (`config`, `known_hosts`, `*.pub`) is passed over.
            let key = import::prepare(&path, "", true).ok()?;
            Some(FoundKey {
                path,
                name: key.label,
                kind: key.kind,
            })
        })
        .collect();
    keys.sort_by_key(|key| key.name.to_lowercase());
    keys
}

/// Whether the vault has `found` already: the same key, or an entry that points to its file.
pub(super) fn is_known(found: &FoundKey, identities: &[Identity]) -> bool {
    let public_key = public_half(&found.kind);
    let fingerprint = public_key.and_then(key_file::fingerprint);
    identities.iter().any(|identity| match &identity.kind {
        IdentityKind::KeyFile { path, .. } => Path::new(path) == Path::new(&found.path),
        IdentityKind::Agent { fingerprint: own } => own.is_some() && *own == fingerprint,
        kind => {
            let own = public_half(kind).and_then(key_file::fingerprint);
            own.is_some() && own == fingerprint
        }
    })
}

fn public_half(kind: &IdentityKind) -> Option<&str> {
    match kind {
        IdentityKind::StoredKey { public_key, .. }
        | IdentityKind::Certificate { public_key, .. } => Some(public_key),
        IdentityKind::KeyFile { .. } | IdentityKind::Agent { .. } | IdentityKind::Password => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::ids::IdentityId;
    use std::path::PathBuf;

    fn testenv_keys() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testenv/keys")
    }

    fn identity(kind: IdentityKind) -> Identity {
        Identity {
            id: IdentityId::new(),
            label: "key".into(),
            kind,
            created_at: chrono::Utc::now(),
        }
    }

    #[test]
    fn private_keys_are_found_by_what_is_in_them() {
        let dir = tempfile::tempdir().unwrap();
        for (name, to) in [
            ("id_ed25519", "work laptop"),
            ("id_ed25519_passphrase", "id_old"),
            ("id_rsa.pub", "id_rsa.pub"),
        ] {
            std::fs::copy(testenv_keys().join(name), dir.path().join(to)).unwrap();
        }
        std::fs::write(dir.path().join("known_hosts"), "host ssh-ed25519 AAAA\n").unwrap();
        std::fs::write(dir.path().join("config"), "Host web\n").unwrap();
        std::fs::create_dir(dir.path().join("keys")).unwrap();
        let found = keys_in(dir.path());
        let names: Vec<&str> = found.iter().map(|key| key.name.as_str()).collect();
        assert_eq!(names, ["id_old", "work laptop"]);
        assert!(matches!(
            found[0].kind,
            IdentityKind::StoredKey {
                has_passphrase: true,
                ..
            }
        ));
    }

    #[test]
    fn a_missing_folder_has_no_keys() {
        assert!(keys_in(Path::new("/no/such/folder")).is_empty());
    }

    #[test]
    fn a_key_the_vault_has_is_known_whatever_its_name_and_comment() {
        let found = keys_in(&testenv_keys());
        let key = found.iter().find(|key| key.name == "id_ed25519").unwrap();
        assert!(!is_known(key, &[identity(IdentityKind::Password)]));
        let line = public_half(&key.kind).unwrap();
        let stored = IdentityKind::StoredKey {
            public_key: key_file::without_comment(line),
            has_passphrase: false,
        };
        assert!(is_known(key, &[identity(stored)]));
        let in_agent = IdentityKind::Agent {
            fingerprint: key_file::fingerprint(line),
        };
        assert!(is_known(key, &[identity(in_agent)]));
        let any_agent_key = IdentityKind::Agent { fingerprint: None };
        assert!(!is_known(key, &[identity(any_agent_key)]));
        let by_path = IdentityKind::KeyFile {
            path: key.path.clone(),
            has_passphrase: false,
        };
        assert!(is_known(key, &[identity(by_path)]));
    }
}
