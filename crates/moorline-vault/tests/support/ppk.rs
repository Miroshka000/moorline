//! Writes PuTTY PPK v3 files for the import tests (puttygen is not at hand): unencrypted, or
//! encrypted with Argon2id and AES-256-CBC like puttygen's defaults. Format: PuTTY manual,
//! appendix C.

use argon2::{Algorithm, Argon2, Params, Version};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use hmac::{Hmac, KeyInit, Mac};
use russh::keys::ssh_encoding::Encode;
use russh::keys::ssh_key::private::KeypairData;
use russh::keys::ssh_key::{Cipher, PrivateKey};
use sha2::Sha256;

const SALT: [u8; 16] = [0x5a; 16];
const ARGON2_MEMORY_KIB: u32 = 8192;
const ARGON2_PASSES: u32 = 4;
const AES_BLOCK: usize = 16;
const LINE: usize = 64;

/// The private blob PuTTY stores for `key` (ed25519 and RSA).
fn private_blob(key: &PrivateKey) -> Vec<u8> {
    let mut out = Vec::new();
    match key.key_data() {
        KeypairData::Ed25519(pair) => pair.private.to_bytes().as_slice().encode(&mut out).unwrap(),
        KeypairData::Rsa(pair) => {
            let private = pair.private();
            for part in [private.d(), private.p(), private.q(), private.iqmp()] {
                part.encode(&mut out).unwrap();
            }
        }
        other => panic!("the test PPK writer does not do {:?}", other.algorithm()),
    }
    out
}

fn lines(bytes: &[u8]) -> Vec<String> {
    let text = STANDARD.encode(bytes);
    text.as_bytes()
        .chunks(LINE)
        .map(|chunk| String::from_utf8(chunk.to_vec()).unwrap())
        .collect()
}

/// AES key, IV and MAC key from the passphrase, as PPK v3 derives them.
fn derive(passphrase: &str) -> ([u8; 32], [u8; 16], [u8; 32]) {
    let params = Params::new(ARGON2_MEMORY_KIB, ARGON2_PASSES, 1, Some(80)).unwrap();
    let mut out = [0u8; 80];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(passphrase.as_bytes(), &SALT, &mut out)
        .unwrap();
    let (key, rest) = out.split_at(32);
    let (iv, mac_key) = rest.split_at(16);
    (
        key.try_into().unwrap(),
        iv.try_into().unwrap(),
        mac_key.try_into().unwrap(),
    )
}

/// The private blob as the file keeps it: `padded` is what the MAC covers, `stored` what the
/// file holds (encrypted when there is a passphrase).
struct PrivatePart {
    padded: Vec<u8>,
    stored: Vec<u8>,
    mac_key: Vec<u8>,
    /// The key-derivation lines of an encrypted file.
    kdf: String,
}

fn plain(private: Vec<u8>) -> PrivatePart {
    PrivatePart {
        padded: private.clone(),
        stored: private,
        mac_key: Vec::new(),
        kdf: String::new(),
    }
}

fn encrypted(mut private: Vec<u8>, passphrase: &str) -> PrivatePart {
    private.resize(private.len().div_ceil(AES_BLOCK) * AES_BLOCK, 0);
    let (aes_key, iv, mac_key) = derive(passphrase);
    let mut stored = private.clone();
    Cipher::Aes256Cbc
        .encrypt(&aes_key, &iv, &mut stored)
        .unwrap();
    let kdf = format!(
        "Key-Derivation: Argon2id\nArgon2-Memory: {ARGON2_MEMORY_KIB}\nArgon2-Passes: \
         {ARGON2_PASSES}\nArgon2-Parallelism: 1\nArgon2-Salt: {}\n",
        hex::encode(SALT)
    );
    PrivatePart {
        padded: private,
        stored,
        mac_key: mac_key.to_vec(),
        kdf,
    }
}

/// `Private-MAC`: HMAC-SHA256 over the fields, each as an SSH string.
fn private_mac(mac_key: &[u8], fields: [&[u8]; 5]) -> String {
    let mut mac_data = Vec::new();
    for field in fields {
        field.encode(&mut mac_data).unwrap();
    }
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(mac_key).unwrap();
    mac.update(&mac_data);
    hex::encode(mac.finalize().into_bytes())
}

/// A PPK v3 file of `key`, encrypted when `passphrase` is given.
pub fn ppk_v3(key: &PrivateKey, comment: &str, passphrase: Option<&str>) -> String {
    let algorithm = key.algorithm().to_string();
    let public = key.public_key().to_bytes().unwrap();
    let (encryption, private) = match passphrase {
        Some(passphrase) => ("aes256-cbc", encrypted(private_blob(key), passphrase)),
        None => ("none", plain(private_blob(key))),
    };
    let fields = [
        algorithm.as_bytes(),
        encryption.as_bytes(),
        comment.as_bytes(),
        public.as_slice(),
        private.padded.as_slice(),
    ];
    let mac = private_mac(&private.mac_key, fields);
    let (public_lines, private_lines) = (lines(&public), lines(&private.stored));
    format!(
        "PuTTY-User-Key-File-3: {algorithm}\nEncryption: {encryption}\nComment: {comment}\n\
         Public-Lines: {}\n{}\n{}Private-Lines: {}\n{}\nPrivate-MAC: {mac}\n",
        public_lines.len(),
        public_lines.join("\n"),
        private.kdf,
        private_lines.len(),
        private_lines.join("\n"),
    )
}
