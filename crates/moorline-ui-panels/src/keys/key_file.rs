//! What a private key file is, without decrypting it: its format, whether a passphrase protects
//! it and, where the file carries it in the clear, its public key.

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
use sha2::{Digest, Sha256};

const OPENSSH_BEGIN: &str = "-----BEGIN OPENSSH PRIVATE KEY-----";
const OPENSSH_END: &str = "-----END OPENSSH PRIVATE KEY-----";
const OPENSSH_MAGIC: &[u8] = b"openssh-key-v1\0";
const PPK_PREFIX: &str = "PuTTY-User-Key-File-";
const NO_CIPHER: &[u8] = b"none";

/// The file format of a private key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyFormat {
    /// `ssh-keygen`'s format since OpenSSH 7.8.
    OpenSsh,
    /// PuTTY.
    Ppk,
    /// PKCS#1 / PKCS#8 / SEC1 PEM: the public half is not readable without the private one.
    Pem,
}

/// What a private key file shows without its passphrase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyFileInfo {
    pub format: KeyFormat,
    /// `type base64 [comment]`, when the file carries it in the clear.
    pub public_key: Option<String>,
    pub encrypted: bool,
}

/// Why the text is not a usable private key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyFileError {
    /// Not a private key in a format we know.
    NotAKey,
    /// Looks like a key, but the structure is broken.
    Damaged,
}

/// Inspects the text of a private key file.
pub fn inspect(text: &str) -> Result<KeyFileInfo, KeyFileError> {
    let text = text.trim_start_matches('\u{feff}').trim();
    if text.starts_with(OPENSSH_BEGIN) {
        return openssh(text);
    }
    if text.starts_with(PPK_PREFIX) {
        return ppk(text);
    }
    let first = text.lines().next().unwrap_or_default();
    if first.starts_with("-----BEGIN ") && first.ends_with("PRIVATE KEY-----") {
        let encrypted = first.contains("ENCRYPTED") || text.contains("Proc-Type: 4,ENCRYPTED");
        return Ok(KeyFileInfo {
            format: KeyFormat::Pem,
            public_key: None,
            encrypted,
        });
    }
    Err(KeyFileError::NotAKey)
}

/// The key line of a `.pub` (or `-cert.pub`) file: `type base64 [comment]`.
pub fn public_key_line(text: &str) -> Option<String> {
    let line = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'))?;
    let mut words = line.split_whitespace();
    let (kind, blob) = (words.next()?, words.next()?);
    let decoded = STANDARD.decode(blob).ok()?;
    let (inner_kind, _) = read_string(&decoded)?;
    (inner_kind == kind.as_bytes()).then(|| line.to_owned())
}

/// `SHA256:…` fingerprint of a public key line, as `ssh-keygen -l` prints it.
pub fn fingerprint(public_key_line: &str) -> Option<String> {
    let blob = public_key_line.split_whitespace().nth(1)?;
    let bytes = STANDARD.decode(blob).ok()?;
    Some(format!(
        "SHA256:{}",
        STANDARD_NO_PAD.encode(Sha256::digest(&bytes))
    ))
}

/// The key type and base64 blob of a key line, without the comment.
pub fn without_comment(public_key_line: &str) -> String {
    public_key_line
        .split_whitespace()
        .take(2)
        .collect::<Vec<_>>()
        .join(" ")
}

fn openssh(text: &str) -> Result<KeyFileInfo, KeyFileError> {
    let body: String = text
        .lines()
        .map(str::trim)
        .take_while(|line| *line != OPENSSH_END)
        .skip(1)
        .collect();
    let bytes = STANDARD.decode(body).map_err(|_| KeyFileError::Damaged)?;
    let rest = bytes
        .strip_prefix(OPENSSH_MAGIC)
        .ok_or(KeyFileError::Damaged)?;
    let (cipher, rest) = read_string(rest).ok_or(KeyFileError::Damaged)?;
    let (_kdf, rest) = read_string(rest).ok_or(KeyFileError::Damaged)?;
    let (_kdf_options, rest) = read_string(rest).ok_or(KeyFileError::Damaged)?;
    let (count, rest) = read_u32(rest).ok_or(KeyFileError::Damaged)?;
    if count == 0 {
        return Err(KeyFileError::Damaged);
    }
    let (blob, _) = read_string(rest).ok_or(KeyFileError::Damaged)?;
    Ok(KeyFileInfo {
        format: KeyFormat::OpenSsh,
        public_key: Some(blob_to_line(blob)?),
        encrypted: cipher != NO_CIPHER,
    })
}

fn ppk(text: &str) -> Result<KeyFileInfo, KeyFileError> {
    let mut lines = text.lines().map(str::trim);
    let mut kind = None;
    let mut encrypted = false;
    let mut comment = String::new();
    let mut blob = String::new();
    while let Some(line) = lines.next() {
        let Some((key, value)) = line.split_once(": ") else {
            continue;
        };
        match key {
            _ if key.starts_with(PPK_PREFIX) => kind = Some(value.to_owned()),
            "Encryption" => encrypted = value != "none",
            "Comment" => comment = value.to_owned(),
            "Public-Lines" => {
                let count: usize = value.parse().map_err(|_| KeyFileError::Damaged)?;
                blob = lines.by_ref().take(count).collect();
            }
            _ => {}
        }
    }
    let kind = kind.ok_or(KeyFileError::Damaged)?;
    let decoded = STANDARD.decode(&blob).map_err(|_| KeyFileError::Damaged)?;
    let line = blob_to_line(&decoded)?;
    if !line.starts_with(&kind) {
        return Err(KeyFileError::Damaged);
    }
    let public_key = if comment.is_empty() {
        line
    } else {
        format!("{line} {comment}")
    };
    Ok(KeyFileInfo {
        format: KeyFormat::Ppk,
        public_key: Some(public_key),
        encrypted,
    })
}

/// `type base64` from a public key blob, whose first field is the type.
fn blob_to_line(blob: &[u8]) -> Result<String, KeyFileError> {
    let (kind, _) = read_string(blob).ok_or(KeyFileError::Damaged)?;
    let kind = std::str::from_utf8(kind).map_err(|_| KeyFileError::Damaged)?;
    if kind.is_empty() || !kind.is_ascii() {
        return Err(KeyFileError::Damaged);
    }
    Ok(format!("{kind} {}", STANDARD.encode(blob)))
}

fn read_u32(bytes: &[u8]) -> Option<(u32, &[u8])> {
    let (head, rest) = bytes.split_first_chunk::<4>()?;
    Some((u32::from_be_bytes(*head), rest))
}

fn read_string(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let (len, rest) = read_u32(bytes)?;
    let len = usize::try_from(len).ok()?;
    (rest.len() >= len).then(|| rest.split_at(len))
}

#[cfg(test)]
mod tests;
