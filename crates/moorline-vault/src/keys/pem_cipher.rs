use cbc::Decryptor;
use cbc::cipher::block_padding::Pkcs7;
use cbc::cipher::{BlockCipherDecrypt, BlockModeDecrypt, KeyInit, KeyIvInit};
use zeroize::Zeroizing;

/// A `DEK-Info` cipher of traditional PEM encryption the vault opens: the ones `ssh-keygen -m
/// PEM`, `openssl` and PuTTYgen write. All run in CBC mode with PKCS#7 padding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PemCipher {
    Aes128,
    Aes192,
    Aes256,
    DesEde3,
    Des,
}

impl PemCipher {
    /// The cipher of an OpenSSL name (`AES-128-CBC`, any case).
    pub(super) fn from_name(name: &str) -> Option<Self> {
        let cipher = match name.to_ascii_uppercase().as_str() {
            "AES-128-CBC" => Self::Aes128,
            "AES-192-CBC" => Self::Aes192,
            "AES-256-CBC" => Self::Aes256,
            "DES-EDE3-CBC" => Self::DesEde3,
            "DES-CBC" => Self::Des,
            _ => return None,
        };
        Some(cipher)
    }

    pub(super) fn key_len(self) -> usize {
        match self {
            Self::Aes128 => 16,
            Self::Aes192 | Self::DesEde3 => 24,
            Self::Aes256 => 32,
            Self::Des => 8,
        }
    }

    /// IV length, which is also the block size.
    pub(super) fn iv_len(self) -> usize {
        match self {
            Self::Aes128 | Self::Aes192 | Self::Aes256 => 16,
            Self::DesEde3 | Self::Des => 8,
        }
    }

    /// The plaintext of `body` without its padding; `None` when the padding is wrong (almost
    /// always what a wrong passphrase gives) or a length does not fit the cipher.
    pub(super) fn decrypt(self, key: &[u8], iv: &[u8], body: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
        let mut buffer = Zeroizing::new(body.to_vec());
        let len = match self {
            Self::Aes128 => unpadded::<aes::Aes128>(key, iv, &mut buffer),
            Self::Aes192 => unpadded::<aes::Aes192>(key, iv, &mut buffer),
            Self::Aes256 => unpadded::<aes::Aes256>(key, iv, &mut buffer),
            Self::DesEde3 => unpadded::<des::TdesEde3>(key, iv, &mut buffer),
            Self::Des => unpadded::<des::Des>(key, iv, &mut buffer),
        }?;
        buffer.truncate(len);
        Some(buffer)
    }
}

/// Decrypts `buffer` in place; the length of the plaintext without padding.
fn unpadded<C: BlockCipherDecrypt + KeyInit>(
    key: &[u8],
    iv: &[u8],
    buffer: &mut [u8],
) -> Option<usize> {
    let decryptor = Decryptor::<C>::new_from_slices(key, iv).ok()?;
    decryptor
        .decrypt_padded::<Pkcs7>(buffer)
        .ok()
        .map(<[u8]>::len)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_the_openssl_names() {
        for (name, cipher, key, iv) in [
            ("AES-128-CBC", PemCipher::Aes128, 16, 16),
            ("aes-192-cbc", PemCipher::Aes192, 24, 16),
            ("AES-256-CBC", PemCipher::Aes256, 32, 16),
            ("DES-EDE3-CBC", PemCipher::DesEde3, 24, 8),
            ("DES-CBC", PemCipher::Des, 8, 8),
        ] {
            assert_eq!(PemCipher::from_name(name), Some(cipher), "{name}");
            assert_eq!((cipher.key_len(), cipher.iv_len()), (key, iv), "{name}");
        }
        for name in ["CAMELLIA-128-CBC", "AES-128-CFB", ""] {
            assert_eq!(PemCipher::from_name(name), None, "{name}");
        }
    }

    #[test]
    fn a_wrong_length_or_padding_is_none() {
        let cipher = PemCipher::Aes128;
        assert!(cipher.decrypt(&[0; 15], &[0; 16], &[0; 16]).is_none());
        assert!(cipher.decrypt(&[0; 16], &[0; 8], &[0; 16]).is_none());
        assert!(cipher.decrypt(&[0; 16], &[0; 16], &[0; 15]).is_none());
    }
}
