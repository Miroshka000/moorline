//! Reading a private key file from disk into what `IdentityStore::add_identity` takes.

use super::key_file::{self, KeyFileError, KeyFormat};
use moorline_api::KError;
use moorline_api::model::IdentityKind;
use moorline_api::secret::SecretBytes;
use std::io::Read;
use std::path::Path;

/// Key and `.pub` files are a few KiB (RSA 16384 stays under 16 KiB); anything larger is not a
/// key, and is never read whole into memory.
const MAX_KEY_FILE_BYTES: u64 = 64 * 1024;

/// What to add to the vault for one key file.
pub struct KeyImport {
    pub label: String,
    pub kind: IdentityKind,
    /// The file's bytes when the vault keeps a copy (`StoredKey`, `Certificate`).
    pub private_key: Option<SecretBytes>,
}

/// Why a key file cannot be added.
#[derive(Debug, Clone, PartialEq)]
pub enum KeyImportError {
    Read(String),
    Key(KeyFileError),
    /// A PEM key without a `.pub` file next to it: its public half cannot be shown.
    NoPublicKey,
}

/// Reads the key at `path` and decides how to keep it: a copy in the vault (`store_copy`, with
/// its certificate if `<path>-cert.pub` exists) or a reference to the file. Blocking.
pub fn prepare(path: &str, label: &str, store_copy: bool) -> Result<KeyImport, KeyImportError> {
    let bytes = SecretBytes::new(
        read_small(path).map_err(|e| KeyImportError::Read(format!("{path}: {e}")))?,
    );
    let text = std::str::from_utf8(bytes.expose())
        .map_err(|_| KeyImportError::Key(KeyFileError::NotAKey))?;
    let info = key_file::inspect(text).map_err(KeyImportError::Key)?;
    let public_key = public_key_line(path, info.public_key)?;
    let label = match label.trim() {
        "" => default_label(path),
        label => label.to_owned(),
    };
    let has_passphrase = info.encrypted;
    if !store_copy {
        let path = path.to_owned();
        let kind = IdentityKind::KeyFile {
            path,
            has_passphrase,
        };
        return Ok(KeyImport {
            label,
            kind,
            private_key: None,
        });
    }
    let kind = stored_kind(path, info.format, public_key, has_passphrase);
    Ok(KeyImport {
        label,
        kind,
        private_key: Some(bytes),
    })
}

/// The public key to show: the key file's own (`in_file`), with the comment of the `.pub`
/// file next to it when that is the same key; the `.pub` file alone when the key file hides
/// its public half (PEM).
fn public_key_line(path: &str, in_file: Option<String>) -> Result<String, KeyImportError> {
    match (in_file, read_line(&format!("{path}.pub"))) {
        (Some(key), Some(line)) if key_file::without_comment(&line) == key => Ok(line),
        (Some(key), _) => Ok(key),
        (None, Some(line)) => Ok(line),
        (None, None) => Err(KeyImportError::NoPublicKey),
    }
}

/// A key kept in the vault: with its certificate when an OpenSSH key has `<path>-cert.pub`.
fn stored_kind(
    path: &str,
    format: KeyFormat,
    public_key: String,
    has_passphrase: bool,
) -> IdentityKind {
    let certificate = (format == KeyFormat::OpenSsh)
        .then(|| read_line(&format!("{path}-cert.pub")))
        .flatten();
    match certificate {
        Some(certificate) => IdentityKind::Certificate {
            public_key,
            certificate,
        },
        None => IdentityKind::StoredKey {
            public_key,
            has_passphrase,
        },
    }
}

/// The public key line of a key file identity: its `.pub` file, else the key file itself.
/// Blocking.
pub fn public_key_of_file(path: &str) -> Result<String, KError> {
    if let Some(line) = read_line(&format!("{path}.pub")) {
        return Ok(line);
    }
    let bytes = read_small(path).map_err(|e| KError::Io(format!("{path}: {e}")))?;
    let text = String::from_utf8_lossy(&bytes);
    key_file::inspect(&text)
        .ok()
        .and_then(|info| info.public_key)
        .ok_or_else(|| KError::NotFound(format!("{path}.pub")))
}

/// The file name: `id_ed25519` for `~/.ssh/id_ed25519`.
pub fn default_label(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_owned())
}

fn read_line(path: &str) -> Option<String> {
    let bytes = read_small(path).ok()?;
    key_file::public_key_line(&String::from_utf8_lossy(&bytes))
}

/// The whole file if it is no larger than a key file can be; `InvalidData` otherwise.
pub(crate) fn read_small(path: &str) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(MAX_KEY_FILE_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_KEY_FILE_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "too large for a key file",
        ));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn testenv_keys() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testenv/keys")
    }

    fn key(name: &str) -> String {
        testenv_keys().join(name).to_string_lossy().into_owned()
    }

    #[test]
    fn a_stored_copy_keeps_the_bytes_and_the_pub_comment() {
        let import = prepare(&key("id_ed25519"), "", true).unwrap();
        assert_eq!(import.label, "id_ed25519");
        let IdentityKind::StoredKey {
            public_key,
            has_passphrase,
        } = &import.kind
        else {
            panic!("{:?}", import.kind);
        };
        assert!(public_key.ends_with("tester@moorline-testenv"));
        assert!(!has_passphrase);
        let bytes = import.private_key.unwrap();
        assert!(
            bytes
                .expose()
                .starts_with(b"-----BEGIN OPENSSH PRIVATE KEY-----")
        );
    }

    #[test]
    fn a_certificate_next_to_the_key_comes_along() {
        let import = prepare(&key("id_cert"), "ci", true).unwrap();
        assert_eq!(import.label, "ci");
        assert!(matches!(
            &import.kind,
            IdentityKind::Certificate { certificate, .. }
                if certificate.starts_with("ssh-ed25519-cert-v01@openssh.com ")
        ));
    }

    #[test]
    fn a_reference_keeps_only_the_path() {
        let path = key("id_ed25519_passphrase");
        let import = prepare(&path, "", false).unwrap();
        assert!(import.private_key.is_none());
        assert_eq!(
            import.kind,
            IdentityKind::KeyFile {
                path: path.clone(),
                has_passphrase: true
            }
        );
        assert!(
            public_key_of_file(&path)
                .unwrap()
                .starts_with("ssh-ed25519 ")
        );
    }

    #[test]
    fn pem_keys_need_a_pub_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("legacy.pem");
        std::fs::write(
            &path,
            "-----BEGIN RSA PRIVATE KEY-----\nAA==\n-----END RSA PRIVATE KEY-----\n",
        )
        .unwrap();
        let path = path.to_string_lossy().into_owned();
        assert_eq!(
            prepare(&path, "", true).err(),
            Some(KeyImportError::NoPublicKey)
        );
        std::fs::copy(key("id_rsa.pub"), format!("{path}.pub")).unwrap();
        let import = prepare(&path, "", true).unwrap();
        assert!(
            matches!(import.kind, IdentityKind::StoredKey { ref public_key, .. } if public_key.starts_with("ssh-rsa "))
        );
    }

    #[test]
    fn large_files_are_not_read_as_keys() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("disk.img");
        std::fs::write(&path, vec![b'A'; (MAX_KEY_FILE_BYTES + 1) as usize]).unwrap();
        let path = path.to_string_lossy().into_owned();
        assert!(matches!(
            prepare(&path, "", true),
            Err(KeyImportError::Read(_))
        ));
        assert!(public_key_of_file(&path).is_err());
    }

    #[test]
    fn unreadable_and_foreign_files_are_refused() {
        assert!(matches!(
            prepare(&key("missing"), "", true),
            Err(KeyImportError::Read(_))
        ));
        assert_eq!(
            prepare(&key("id_ed25519.pub"), "", true).err(),
            Some(KeyImportError::Key(KeyFileError::NotAKey))
        );
    }
}
