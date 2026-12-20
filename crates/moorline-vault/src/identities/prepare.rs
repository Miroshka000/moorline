use super::material::SecretMaterial;
use crate::error::{VResult, VaultError};
use crate::keys::{ImportedKey, import_private_key};
use moorline_api::model::IdentityKind;
use moorline_api::secret::{Secret, SecretBytes};
use russh::keys::ssh_key::{Certificate, PublicKey};

/// An identity ready to store: the kind as it is listed and the secret material behind it.
pub(super) struct Prepared {
    pub(super) kind: IdentityKind,
    pub(super) material: SecretMaterial,
}

fn invalid(reason: &str) -> VaultError {
    VaultError::Invalid(reason.to_owned())
}

fn owned(secret: Option<Secret>) -> Option<String> {
    secret.map(|s| s.expose().to_owned())
}

/// Checks that `kind` comes with the material it needs and no other, and reads stored keys: the
/// public key is filled in from the private key, PEM and PPK become OpenSSH, a passphrase must
/// open its key, and a certificate must belong to its key. Slow for passphrase-protected keys
/// (bcrypt): call it off the async threads.
pub(super) fn prepare(
    kind: IdentityKind,
    private_key: Option<SecretBytes>,
    secret: Option<Secret>,
) -> VResult<Prepared> {
    let takes_key = matches!(
        kind,
        IdentityKind::StoredKey { .. } | IdentityKind::Certificate { .. }
    );
    if !takes_key && private_key.is_some() {
        return Err(invalid("only stored keys take a private key"));
    }
    let required = || private_key.ok_or_else(|| invalid("a stored key needs its private key"));
    match kind {
        IdentityKind::StoredKey {
            public_key,
            has_passphrase,
        } => stored_key(required()?, secret, public_key, has_passphrase),
        IdentityKind::Certificate {
            public_key,
            certificate,
        } => certificate_key(required()?, secret, public_key, certificate),
        IdentityKind::Password => {
            let secret = secret.ok_or_else(|| invalid("a password identity needs the password"))?;
            Ok(Prepared {
                kind: IdentityKind::Password,
                material: SecretMaterial {
                    private_key: None,
                    secret: owned(Some(secret)),
                },
            })
        }
        IdentityKind::Agent { .. } if secret.is_some() => {
            Err(invalid("an agent identity holds no secret"))
        }
        kind @ (IdentityKind::KeyFile { .. } | IdentityKind::Agent { .. }) => Ok(Prepared {
            kind,
            material: SecretMaterial {
                private_key: None,
                secret: owned(secret),
            },
        }),
    }
}

/// A stored key: the public key line, whether the stored text is encrypted, and the material.
struct ReadKey {
    public_key: String,
    encrypted: bool,
    /// The vault read the key (`public_key` is derived from it), rather than keeping it as given.
    parsed: bool,
    material: SecretMaterial,
}

/// Reads the key; bytes in no known format are kept as given with the caller's public key.
fn read_key(
    key: SecretBytes,
    secret: Option<Secret>,
    given_public_key: String,
    given_encrypted: bool,
) -> VResult<ReadKey> {
    let passphrase = secret.as_ref().map(Secret::expose);
    let read = match import_private_key(key.expose(), passphrase)? {
        ImportedKey::Parsed {
            mut private_key,
            public_key,
            encrypted,
        } => ReadKey {
            public_key,
            encrypted,
            parsed: true,
            material: SecretMaterial {
                private_key: Some(std::mem::take(&mut *private_key)),
                // Kept only while the stored text needs it.
                secret: if encrypted { owned(secret) } else { None },
            },
        },
        ImportedKey::Opaque => ReadKey {
            public_key: given_public_key,
            encrypted: given_encrypted,
            parsed: false,
            material: SecretMaterial {
                private_key: Some(key.expose().to_vec()),
                secret: owned(secret),
            },
        },
    };
    Ok(read)
}

fn stored_key(
    private_key: SecretBytes,
    secret: Option<Secret>,
    public_key: String,
    has_passphrase: bool,
) -> VResult<Prepared> {
    let read = read_key(private_key, secret, public_key, has_passphrase)?;
    Ok(Prepared {
        kind: IdentityKind::StoredKey {
            public_key: read.public_key,
            has_passphrase: read.encrypted,
        },
        material: read.material,
    })
}

fn certificate_key(
    private_key: SecretBytes,
    secret: Option<Secret>,
    public_key: String,
    certificate: String,
) -> VResult<Prepared> {
    let certificate = certificate.trim().to_owned();
    let parsed = Certificate::from_openssh(&certificate)
        .map_err(|_| invalid("the certificate is not an OpenSSH certificate"))?;
    let read = read_key(private_key, secret, public_key, false)?;
    // A key kept as given has no public key of its own to compare with.
    if read.parsed {
        let key = PublicKey::from_openssh(&read.public_key)
            .map_err(|e| VaultError::Internal(format!("re-reading a public key: {e}")))?;
        if key.key_data() != parsed.public_key() {
            return Err(invalid("the certificate is for another key"));
        }
    }
    Ok(Prepared {
        kind: IdentityKind::Certificate {
            public_key: read.public_key,
            certificate,
        },
        material: read.material,
    })
}
