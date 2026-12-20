use super::random_bytes;
use crate::error::{VResult, VaultError};
use chacha20poly1305::aead::{Aead, Payload};
use chacha20poly1305::{KeyInit, XChaCha20Poly1305, XNonce};
use zeroize::Zeroizing;

/// XChaCha20 nonce: random per message, long enough that collisions never matter.
const NONCE_LEN: usize = 24;

fn cipher(key: &[u8]) -> VResult<XChaCha20Poly1305> {
    XChaCha20Poly1305::new_from_slice(key)
        .map_err(|_| VaultError::Internal("a vault key has the wrong length".into()))
}

/// `nonce ‖ ciphertext ‖ tag` of `plaintext` under `key`, bound to `aad`.
pub(crate) fn seal(key: &[u8], aad: &[u8], plaintext: &[u8]) -> VResult<Vec<u8>> {
    let nonce = random_bytes::<NONCE_LEN>()?;
    let payload = Payload {
        msg: plaintext,
        aad,
    };
    let sealed = cipher(key)?
        .encrypt(&XNonce::from(nonce), payload)
        .map_err(|_| VaultError::Internal("encryption failed".into()))?;
    let mut out = Vec::with_capacity(NONCE_LEN + sealed.len());
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&sealed);
    Ok(out)
}

/// The plaintext of a [`seal`]ed `blob`; `None` when the key, the AAD or the bytes do not match.
pub(crate) fn open(key: &[u8], aad: &[u8], blob: &[u8]) -> VResult<Option<Zeroizing<Vec<u8>>>> {
    let Some((nonce, sealed)) = blob.split_at_checked(NONCE_LEN) else {
        return Ok(None);
    };
    let nonce =
        <&XNonce>::try_from(nonce).map_err(|_| VaultError::Internal("nonce length".into()))?;
    let payload = Payload { msg: sealed, aad };
    Ok(cipher(key)?
        .decrypt(nonce, payload)
        .ok()
        .map(Zeroizing::new))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_rejects_any_change() {
        let key = [3u8; 32];
        let blob = seal(&key, b"hosts\0id", b"secret").unwrap();
        assert_eq!(
            open(&key, b"hosts\0id", &blob).unwrap().unwrap().as_slice(),
            b"secret"
        );
        assert!(open(&[4u8; 32], b"hosts\0id", &blob).unwrap().is_none());
        assert!(open(&key, b"hosts\0other", &blob).unwrap().is_none());
        let mut flipped = blob.clone();
        let last = flipped.len() - 1;
        flipped[last] ^= 1;
        assert!(open(&key, b"hosts\0id", &flipped).unwrap().is_none());
        assert!(open(&key, b"hosts\0id", &blob[..10]).unwrap().is_none());
    }

    #[test]
    fn every_seal_uses_a_new_nonce() {
        let key = [3u8; 32];
        assert_ne!(
            seal(&key, b"", b"x").unwrap(),
            seal(&key, b"", b"x").unwrap()
        );
    }
}
