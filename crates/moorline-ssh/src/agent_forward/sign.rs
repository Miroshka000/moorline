//! Signatures of the forwarded agent: made here with a vault or file key, or by the system agent.

use super::keyring::{KeySource, OfferedKey};
use super::protocol::{self, RSA_SHA2_256, RSA_SHA2_512, SignRequest};
use crate::keys::{AskPassphrase, file_key_text, unlock, vault_key_text};
use crate::options::SystemAgent;
use crate::system_agent;
use moorline_api::store::SecretSource;
use russh::keys::signature::Signer;
use russh::keys::ssh_encoding::Encode;
use russh::keys::ssh_key::Signature;
use russh::keys::ssh_key::private::KeypairData;
use russh::keys::{HashAlg, PrivateKey};

/// What signing needs besides the key.
pub(crate) struct Signing<'a> {
    pub secrets: &'a dyn SecretSource,
    pub ask: &'a dyn AskPassphrase,
    pub system: &'a SystemAgent,
}

/// The reply body for `request`, signed with `key`; `None` when it cannot be made.
/// `frame` is the whole request, passed on as it is to the system agent.
pub(crate) async fn sign(
    key: &OfferedKey,
    request: &SignRequest<'_>,
    frame: &[u8],
    with: &Signing<'_>,
) -> Option<Vec<u8>> {
    let private = match &key.source {
        KeySource::System => return proxy(frame, with.system).await,
        KeySource::Vault(identity) => {
            let text = vault_key_text(with.secrets, *identity).await.ok()?;
            let stored = with.secrets.secret(*identity).await.ok().flatten();
            unlock(text, &key.label, stored, with.ask).await?
        }
        KeySource::KeyFile { identity, path } => {
            let text = file_key_text(path).await?;
            let stored = with.secrets.secret(*identity).await.ok().flatten();
            unlock(text, &key.label, stored, with.ask).await?
        }
    };
    let signature = signature(&private, request.data, request.flags)?;
    Some(protocol::sign_response(&signature.encode_vec().ok()?))
}

/// Signs `data`; RSA uses the SHA-2 hash the flags ask for (SHA-1 only when they ask for none).
fn signature(key: &PrivateKey, data: &[u8], flags: u32) -> Option<Signature> {
    match key.key_data() {
        KeypairData::Rsa(rsa) => {
            let hash = if flags & RSA_SHA2_512 != 0 {
                Some(HashAlg::Sha512)
            } else if flags & RSA_SHA2_256 != 0 {
                Some(HashAlg::Sha256)
            } else {
                None
            };
            (rsa, hash).try_sign(data).ok()
        }
        other => other.try_sign(data).ok(),
    }
}

/// Passes `frame` to the system agent and returns its answer.
async fn proxy(frame: &[u8], system: &SystemAgent) -> Option<Vec<u8>> {
    let mut agent = system_agent::connect(system).await?;
    let exchange = async {
        protocol::write_frame(&mut agent, frame).await.ok()?;
        protocol::read_frame(&mut agent).await.ok()
    };
    tokio::time::timeout(system_agent::SIGN_TIMEOUT, exchange)
        .await
        .ok()
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_testkit::env::{TestEnv, TestKey};
    use russh::keys::signature::Verifier;

    fn key(which: TestKey) -> PrivateKey {
        russh::keys::decode_secret_key(&TestEnv::from_env().private_key(which).unwrap(), None)
            .unwrap()
    }

    #[test]
    fn signatures_verify_and_rsa_follows_the_flags() {
        let ed = key(TestKey::Ed25519);
        let sig = signature(&ed, b"data", 0).unwrap();
        ed.public_key().key_data().verify(b"data", &sig).unwrap();

        let rsa = key(TestKey::Rsa);
        for (flags, name) in [
            (RSA_SHA2_512, "rsa-sha2-512"),
            (RSA_SHA2_256, "rsa-sha2-256"),
        ] {
            let sig = signature(&rsa, b"data", flags).unwrap();
            assert_eq!(sig.algorithm().as_str(), name);
            rsa.public_key().key_data().verify(b"data", &sig).unwrap();
        }
    }
}
