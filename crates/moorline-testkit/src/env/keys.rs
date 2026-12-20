//! Key material of the testenv (`testenv/keys/`). TEST-ONLY keys: they open nothing but the
//! local testenv containers.

use super::{Server, TestEnv};
use crate::ssh_keys::fingerprint;
use std::io;
use std::path::PathBuf;

/// A login key of the test users.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestKey {
    /// In `authorized_keys`.
    Ed25519,
    /// RSA 3072 in `authorized_keys` (rsa-sha2-256/512).
    Rsa,
    /// In `authorized_keys`, encrypted with [`TestEnv::passphrase`].
    Ed25519Passphrase,
    /// NOT in `authorized_keys`: logs in only with [`TestEnv::certificate`].
    Certificate,
}

impl TestKey {
    fn file(self) -> &'static str {
        match self {
            TestKey::Ed25519 => "id_ed25519",
            TestKey::Rsa => "id_rsa",
            TestKey::Ed25519Passphrase => "id_ed25519_passphrase",
            TestKey::Certificate => "id_cert",
        }
    }
}

fn read(path: PathBuf) -> io::Result<String> {
    std::fs::read_to_string(&path)
        .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))
}

impl TestEnv {
    /// Path of a private key; its `.pub` sits next to it. Tools that check permissions (the
    /// `ssh` client) need a copy with owner-only access: git does not keep file modes.
    pub fn key_path(&self, key: TestKey) -> PathBuf {
        self.dir.join("keys").join(key.file())
    }

    /// OpenSSH private key text.
    pub fn private_key(&self, key: TestKey) -> io::Result<String> {
        read(self.key_path(key))
    }

    /// OpenSSH public key line.
    pub fn public_key(&self, key: TestKey) -> io::Result<String> {
        read(self.dir.join("keys").join(format!("{}.pub", key.file())))
    }

    /// The user CA's certificate for [`TestKey::Certificate`] (principals: all three users).
    pub fn certificate(&self) -> io::Result<String> {
        read(self.dir.join("keys").join("id_cert-cert.pub"))
    }

    /// Password of every test user.
    pub fn password(&self) -> io::Result<String> {
        read(self.dir.join("keys").join("password")).map(|p| p.trim_end().to_owned())
    }

    /// Passphrase of [`TestKey::Ed25519Passphrase`].
    pub fn passphrase(&self) -> io::Result<String> {
        read(self.dir.join("keys").join("passphrase")).map(|p| p.trim_end().to_owned())
    }

    /// The ed25519 host key line `server` presents (fixed, so known-host tests can expect it).
    pub fn host_key(&self, server: Server) -> io::Result<String> {
        let path = self
            .dir
            .join("keys/hostkeys")
            .join(server.name())
            .join("ssh_host_ed25519_key.pub");
        read(path).map(|line| line.trim_end().to_owned())
    }

    /// `SHA256:…` fingerprint of [`Self::host_key`].
    pub fn host_key_fingerprint(&self, server: Server) -> io::Result<String> {
        let line = self.host_key(server)?;
        fingerprint(&line)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "not an OpenSSH public key"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn committed_keys_are_readable_and_consistent() {
        let env = TestEnv::from_env();
        for key in [
            TestKey::Ed25519,
            TestKey::Rsa,
            TestKey::Ed25519Passphrase,
            TestKey::Certificate,
        ] {
            let private = env.private_key(key).unwrap();
            assert!(
                private.starts_with("-----BEGIN OPENSSH PRIVATE KEY-----"),
                "{key:?}"
            );
            assert!(
                fingerprint(&env.public_key(key).unwrap()).is_some(),
                "{key:?}"
            );
        }
        assert!(
            env.certificate()
                .unwrap()
                .starts_with("ssh-ed25519-cert-v01@openssh.com ")
        );
        assert!(!env.password().unwrap().is_empty());
        let fingerprints: Vec<String> = Server::ALL
            .iter()
            .map(|s| env.host_key_fingerprint(*s).unwrap())
            .collect();
        // From `ssh-keygen -lf testenv/keys/hostkeys/target-a/ssh_host_ed25519_key.pub`.
        assert_eq!(
            fingerprints[1],
            "SHA256:cSnWz+6o+1TS80Dei7719o2+DbL2IabtDlUnDffAa0M"
        );
        assert!(fingerprints.iter().all(|f| f.starts_with("SHA256:")));
        assert_ne!(
            fingerprints[0], fingerprints[1],
            "every server has its own key"
        );
    }
}
