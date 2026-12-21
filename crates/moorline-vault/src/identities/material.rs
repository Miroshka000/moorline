use crate::error::{VResult, VaultError};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

/// Layout version of [`SecretMaterial::encode`].
const FORMAT: u8 = 1;

/// Secret material of one identity, sealed in the `secrets` table: the private key, and the
/// password or key passphrase. Zeroized on drop.
#[derive(Default, Zeroize, ZeroizeOnDrop)]
pub(crate) struct SecretMaterial {
    pub(crate) private_key: Option<Vec<u8>>,
    pub(crate) secret: Option<String>,
}

fn write_field(out: &mut Vec<u8>, field: Option<&[u8]>) -> VResult<()> {
    let Some(bytes) = field else {
        out.push(0);
        return Ok(());
    };
    let len = u32::try_from(bytes.len())
        .map_err(|_| VaultError::Invalid("secret material is too large".into()))?;
    out.push(1);
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(bytes);
    Ok(())
}

fn read_field<'a>(input: &mut &'a [u8]) -> VResult<Option<&'a [u8]>> {
    let damaged = || VaultError::Corrupt("secret material is malformed".into());
    let (&present, rest) = input.split_first().ok_or_else(damaged)?;
    if present == 0 {
        *input = rest;
        return Ok(None);
    }
    let (len, rest) = rest.split_first_chunk::<4>().ok_or_else(damaged)?;
    let len = usize::try_from(u32::from_be_bytes(*len)).map_err(|_| damaged())?;
    let (bytes, rest) = rest.split_at_checked(len).ok_or_else(damaged)?;
    *input = rest;
    Ok(Some(bytes))
}

impl SecretMaterial {
    pub(crate) fn is_empty(&self) -> bool {
        self.private_key.is_none() && self.secret.is_none()
    }

    /// `FORMAT ‖ key ‖ secret`, each field `0`, or `1 ‖ u32 length ‖ bytes`. Binary rather than
    /// JSON, so no copy of the secret is left in an encoder's buffers.
    pub(crate) fn encode(&self) -> VResult<Zeroizing<Vec<u8>>> {
        let key_len = self.private_key.as_ref().map_or(0, Vec::len);
        let secret_len = self.secret.as_ref().map_or(0, String::len);
        let mut out = Zeroizing::new(Vec::with_capacity(11 + key_len + secret_len));
        out.push(FORMAT);
        write_field(&mut out, self.private_key.as_deref())?;
        write_field(&mut out, self.secret.as_deref().map(str::as_bytes))?;
        Ok(out)
    }

    pub(crate) fn decode(bytes: &[u8]) -> VResult<Self> {
        let damaged = || VaultError::Corrupt("secret material is malformed".into());
        let (&format, mut rest) = bytes.split_first().ok_or_else(damaged)?;
        if format != FORMAT {
            return Err(damaged());
        }
        let private_key = read_field(&mut rest)?.map(<[u8]>::to_vec);
        let secret = read_field(&mut rest)?
            .map(|bytes| std::str::from_utf8(bytes).map(str::to_owned))
            .transpose()
            .map_err(|_| damaged())?;
        if !rest.is_empty() {
            return Err(damaged());
        }
        Ok(Self {
            private_key,
            secret,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_every_shape() {
        let shapes = [
            (None, None),
            (Some(vec![0u8, 1, 255]), None),
            (None, Some("pässword 'x'".to_owned())),
            (Some(Vec::new()), Some(String::new())),
        ];
        for (private_key, secret) in shapes {
            let material = SecretMaterial {
                private_key: private_key.clone(),
                secret: secret.clone(),
            };
            let back = SecretMaterial::decode(&material.encode().unwrap()).unwrap();
            assert_eq!(back.private_key, private_key);
            assert_eq!(back.secret, secret);
        }
    }

    #[test]
    fn rejects_malformed_bytes() {
        let good = SecretMaterial {
            private_key: Some(vec![1, 2, 3]),
            secret: None,
        }
        .encode()
        .unwrap();
        for bad in [
            &[][..],
            &[2, 0, 0],
            &good[..good.len() - 1],
            &[1, 1, 0, 0, 0, 9, 1],
        ] {
            assert!(SecretMaterial::decode(bad).is_err(), "{bad:?}");
        }
        let mut trailing = good.to_vec();
        trailing.push(0);
        assert!(SecretMaterial::decode(&trailing).is_err());
    }
}
