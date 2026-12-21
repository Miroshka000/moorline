//! Traditional OpenSSL PEM encryption: `Proc-Type: 4,ENCRYPTED` and `DEK-Info: <cipher>,<iv>`
//! headers, as `ssh-keygen -m PEM`, `openssl` and PuTTYgen's export write them. The key is
//! `EVP_BytesToKey(MD5, passphrase, first 8 bytes of the IV)`, the body CBC with PKCS#7 padding.
//! `russh` opens only RSA keys under AES-128-CBC this way, so the vault decrypts every such key
//! itself and hands `russh` the same key as plain PEM.

use super::pem_cipher::PemCipher;
use super::{needs_passphrase, wrong_passphrase};
use crate::error::{VResult, VaultError};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use zeroize::Zeroizing;

const ENCRYPTED: &str = "Proc-Type: 4,ENCRYPTED";
const DEK_INFO: &str = "DEK-Info:";
const BEGIN: &str = "-----BEGIN ";
const END: &str = "-----END ";
const DASHES: &str = "-----";
const PRIVATE_KEY_END: &str = "PRIVATE KEY-----";
/// `EVP_BytesToKey` takes the first bytes of the IV as its salt.
const SALT_LEN: usize = 8;
const MD5_LEN: usize = 16;
/// Base64 characters per line of the re-armored key.
const PEM_LINE: usize = 64;
/// ASN.1 DER tag of a SEQUENCE: every private key structure is one.
const DER_SEQUENCE: u8 = 0x30;

/// A decrypted key: its PEM label (`RSA PRIVATE KEY`, `EC PRIVATE KEY`…) and the key as
/// unencrypted PEM with that label.
pub(super) struct DecryptedPem {
    pub(super) label: String,
    pub(super) text: Zeroizing<String>,
}

/// Whether `text` carries the traditional encryption headers.
pub(super) fn is_legacy_encrypted(text: &str) -> bool {
    text.lines().any(|line| line.trim() == ENCRYPTED)
}

/// Decrypts a traditional encrypted PEM key. `Invalid` for a cipher the vault does not open, a
/// missing or wrong passphrase, and a damaged file.
pub(super) fn decrypt(text: &str, passphrase: Option<&str>) -> VResult<DecryptedPem> {
    let pem = EncryptedPem::parse(text)?;
    let passphrase = passphrase.ok_or_else(needs_passphrase)?;
    let key = bytes_to_key(
        passphrase.as_bytes(),
        &pem.iv[..SALT_LEN],
        pem.cipher.key_len(),
    );
    let der = pem
        .cipher
        .decrypt(&key, &pem.iv, &pem.body)
        .filter(|der| is_der_sequence(der))
        .ok_or_else(wrong_passphrase)?;
    Ok(DecryptedPem {
        text: armor(&pem.label, &der),
        label: pem.label,
    })
}

struct EncryptedPem {
    label: String,
    cipher: PemCipher,
    iv: Vec<u8>,
    body: Vec<u8>,
}

fn damaged() -> VaultError {
    VaultError::Invalid("the encrypted PEM key is damaged".into())
}

/// Whether `line` begins a private key block (and not, say, a certificate in the same file).
fn begins_private_key(line: &str) -> bool {
    line.starts_with(BEGIN) && line.ends_with(PRIVATE_KEY_END)
}

impl EncryptedPem {
    fn parse(text: &str) -> VResult<Self> {
        let mut lines = text
            .lines()
            .map(str::trim)
            .skip_while(|line| !begins_private_key(line));
        let label = lines
            .next()
            .and_then(|line| line.strip_prefix(BEGIN)?.strip_suffix(DASHES));
        let label = label.ok_or_else(damaged)?.to_owned();
        let (mut dek_info, mut body, mut ended) = (None, String::new(), false);
        for line in lines {
            if line.starts_with(END) {
                ended = line == format!("{END}{label}{DASHES}");
                break;
            }
            match line.strip_prefix(DEK_INFO) {
                Some(info) => dek_info = Some(info.trim()),
                // Other headers and the blank line after them; base64 has no `:`.
                None if line.contains(':') || line.is_empty() => {}
                None => body.push_str(line),
            }
        }
        let (cipher, iv) = cipher_and_iv(dek_info.filter(|_| ended).ok_or_else(damaged)?)?;
        let body = STANDARD.decode(body).map_err(|_| damaged())?;
        if body.is_empty() || body.len() % cipher.iv_len() != 0 {
            return Err(damaged());
        }
        Ok(Self {
            label,
            cipher,
            iv,
            body,
        })
    }
}

/// The cipher and IV of a `DEK-Info` value (`AES-128-CBC,<hex IV>`).
fn cipher_and_iv(dek_info: &str) -> VResult<(PemCipher, Vec<u8>)> {
    let (name, iv) = dek_info.split_once(',').ok_or_else(damaged)?;
    let name = name.trim();
    let cipher = PemCipher::from_name(name).ok_or_else(|| {
        VaultError::Invalid(format!(
            "PEM keys encrypted with {name} are not supported: convert the key with \
             `ssh-keygen -p -f <key file>`"
        ))
    })?;
    let iv = hex::decode(iv.trim()).map_err(|_| damaged())?;
    if iv.len() != cipher.iv_len() || iv.len() < SALT_LEN {
        return Err(damaged());
    }
    Ok((cipher, iv))
}

/// OpenSSL `EVP_BytesToKey` with MD5 and one round: `D_1 = MD5(passphrase ‖ salt)`,
/// `D_i = MD5(D_{i-1} ‖ passphrase ‖ salt)`; the key is `D_1 ‖ D_2 ‖ …` cut to `len`.
fn bytes_to_key(passphrase: &[u8], salt: &[u8], len: usize) -> Zeroizing<Vec<u8>> {
    // Room for the last whole digest, so the buffer never moves and leaves no copy behind.
    let mut key = Zeroizing::new(Vec::with_capacity(len + MD5_LEN));
    while key.len() < len {
        let mut md5 = md5::Context::new();
        md5.consume(&key[key.len().saturating_sub(MD5_LEN)..]);
        md5.consume(passphrase);
        md5.consume(salt);
        let digest = Zeroizing::new(md5.finalize().0);
        key.extend_from_slice(digest.as_slice());
    }
    key.truncate(len);
    key
}

/// Whether `der` is exactly one DER SEQUENCE, as a decrypted key is; a wrong passphrase whose
/// padding happens to look right still fails here.
fn is_der_sequence(der: &[u8]) -> bool {
    let Some((&DER_SEQUENCE, rest)) = der.split_first() else {
        return false;
    };
    let Some((&first, rest)) = rest.split_first() else {
        return false;
    };
    if first < 0x80 {
        return usize::from(first) == rest.len();
    }
    let count = usize::from(first & 0x7f);
    let Some((len, content)) = rest
        .split_at_checked(count)
        .filter(|_| (1..=4).contains(&count))
    else {
        return false;
    };
    let len = len
        .iter()
        .fold(0usize, |total, byte| (total << 8) | usize::from(*byte));
    len == content.len()
}

/// `der` as unencrypted PEM under `label`.
fn armor(label: &str, der: &[u8]) -> Zeroizing<String> {
    let encoded = Zeroizing::new(STANDARD.encode(der));
    let frame = BEGIN.len() + END.len() + 2 * (label.len() + DASHES.len() + 1);
    let lines = encoded.len() + encoded.len().div_ceil(PEM_LINE);
    // Sized up front: growing would leave copies of the key behind.
    let mut text = Zeroizing::new(String::with_capacity(frame + lines));
    text.push_str(BEGIN);
    text.push_str(label);
    text.push_str(DASHES);
    text.push('\n');
    for chunk in encoded.as_bytes().chunks(PEM_LINE) {
        text.extend(chunk.iter().map(|byte| char::from(*byte)));
        text.push('\n');
    }
    text.push_str(END);
    text.push_str(label);
    text.push_str(DASHES);
    text.push('\n');
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    const SALT: [u8; 8] = [0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77];

    #[test]
    fn bytes_to_key_matches_openssl() {
        // `openssl enc -aes-256-cbc -P -md md5 -pass pass:p4-fixture-pass -S 0011223344556677`:
        // its key and IV are the first 48 bytes.
        let expected = "8AADAA39C9702E6AFE689D9D41AEFAC77DE1C59CF17EDBFA253C2E04B6E70CC0\
                        BB0465ACF2C4BDA6581BCBF47F839BDE";
        let key = bytes_to_key(b"p4-fixture-pass", &SALT, 48);
        assert_eq!(hex::encode_upper(key.as_slice()), expected);
        assert_eq!(
            bytes_to_key(b"p4-fixture-pass", &SALT, 8).as_slice(),
            &key[..8]
        );
    }

    #[test]
    fn tells_a_der_sequence() {
        assert!(is_der_sequence(&[0x30, 0x02, 0x05, 0x00]));
        let mut long = vec![0x30, 0x81, 0x80];
        long.extend([0u8; 0x80]);
        assert!(is_der_sequence(&long));
        for bad in [
            &[][..],
            &[0x30],
            &[0x31, 0x00],
            &[0x30, 0x03, 0x05, 0x00],
            &[0x30, 0x80],
            &[0x30, 0x85, 0, 0, 0, 0, 0],
        ] {
            assert!(!is_der_sequence(bad), "{bad:?}");
        }
    }

    #[test]
    fn armor_wraps_lines_like_pem() {
        let text = armor("EC PRIVATE KEY", &[7u8; 100]);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "-----BEGIN EC PRIVATE KEY-----");
        assert_eq!(lines[1].len(), PEM_LINE);
        assert_eq!(lines.last(), Some(&"-----END EC PRIVATE KEY-----"));
        assert_eq!(text.capacity(), text.len(), "sized exactly, never grown");
    }

    fn pem(dek_info: &str, body: &str) -> String {
        format!(
            "-----BEGIN EC PRIVATE KEY-----\n{ENCRYPTED}\nDEK-Info: {dek_info}\n\n{body}\n\
             -----END EC PRIVATE KEY-----\n"
        )
    }

    fn error(text: &str, passphrase: Option<&str>) -> String {
        match decrypt(text, passphrase) {
            Err(VaultError::Invalid(message)) => message,
            Err(other) => panic!("not Invalid: {other:?}"),
            Ok(_) => panic!("decrypted"),
        }
    }

    #[test]
    fn says_what_is_wrong() {
        let iv = "00112233445566778899AABBCCDDEEFF";
        let body = STANDARD.encode([0u8; 32]);
        let unsupported = error(&pem(&format!("CAMELLIA-128-CBC,{iv}"), &body), Some("x"));
        assert!(unsupported.contains("CAMELLIA-128-CBC"), "{unsupported}");
        let missing = error(&pem(&format!("AES-128-CBC,{iv}"), &body), None);
        assert!(missing.contains("passphrase is needed"), "{missing}");
        for broken in [
            pem("AES-128-CBC", &body),
            pem("AES-128-CBC,0011", &body),
            pem(&format!("AES-128-CBC,{iv}"), "not base64!"),
            pem(&format!("AES-128-CBC,{iv}"), &STANDARD.encode([0u8; 20])),
            pem(&format!("AES-128-CBC,{iv}"), &body).replace("-----END EC", "-----END RSA"),
        ] {
            assert!(error(&broken, Some("x")).contains("damaged"), "{broken}");
        }
    }

    #[test]
    fn a_certificate_before_the_key_is_passed_over() {
        let iv = "00112233445566778899AABBCCDDEEFF";
        let key = pem(&format!("AES-128-CBC,{iv}"), &STANDARD.encode([0u8; 32]));
        let bundle = format!("-----BEGIN CERTIFICATE-----\nAAAA\n-----END CERTIFICATE-----\n{key}");
        let missing = error(&bundle, None);
        assert!(missing.contains("passphrase is needed"), "{missing}");
    }
}
