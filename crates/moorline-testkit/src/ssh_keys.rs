//! OpenSSH public key text and `SHA256:` fingerprints, plus look-alike keys for the fakes.

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
use sha2::{Digest, Sha256};

const ED25519: &str = "ssh-ed25519";
/// Line width of the base64 body in an OpenSSH private key file.
const PEM_LINE: usize = 70;

/// `SHA256:<base64>` fingerprint of an OpenSSH public key line (`type base64 [comment]`), as
/// `ssh-keygen -lf` prints it. `None` when the line has no valid base64 key blob.
pub fn fingerprint(public_key_line: &str) -> Option<String> {
    let blob = public_key_line.split_whitespace().nth(1)?;
    let bytes = STANDARD.decode(blob).ok()?;
    Some(format!(
        "SHA256:{}",
        STANDARD_NO_PAD.encode(Sha256::digest(&bytes))
    ))
}

/// The key type and raw key of an `ssh-ed25519` public key line; `None` for anything else.
pub fn ed25519_key_bytes(public_key_line: &str) -> Option<Vec<u8>> {
    let mut words = public_key_line.split_whitespace();
    if words.next()? != ED25519 {
        return None;
    }
    let blob = STANDARD.decode(words.next()?).ok()?;
    let (key_type, rest) = read_string(&blob)?;
    let (key, rest) = read_string(rest)?;
    (key_type == ED25519.as_bytes() && key.len() == 32 && rest.is_empty()).then(|| key.to_vec())
}

/// A well-formed `ssh-ed25519` public key line whose key bytes derive from `seed`. Fakes use it:
/// it parses like a real key, but nobody holds its private half.
pub fn fake_ed25519_public_key(seed: &str, comment: &str) -> String {
    let key = Sha256::digest(seed.as_bytes());
    let mut blob = Vec::with_capacity(51);
    write_string(&mut blob, ED25519.as_bytes());
    write_string(&mut blob, &key);
    format!("{ED25519} {} {comment}", STANDARD.encode(blob))
        .trim_end()
        .to_owned()
}

/// Text shaped like an OpenSSH private key file. Not a usable key: fakes only store and return it.
pub fn fake_private_key(seed: &str) -> String {
    let mut body = b"openssh-key-v1\0moorline-testkit-fake\0".to_vec();
    body.extend_from_slice(&Sha256::digest(seed.as_bytes()));
    let encoded = STANDARD.encode(body);
    let lines: Vec<&str> = encoded
        .as_bytes()
        .chunks(PEM_LINE)
        .filter_map(|chunk| std::str::from_utf8(chunk).ok())
        .collect();
    format!(
        "-----BEGIN OPENSSH PRIVATE KEY-----\n{}\n-----END OPENSSH PRIVATE KEY-----\n",
        lines.join("\n")
    )
}

fn write_string(out: &mut Vec<u8>, value: &[u8]) {
    let len = u32::try_from(value.len()).unwrap_or(u32::MAX);
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(value);
}

fn read_string(input: &[u8]) -> Option<(&[u8], &[u8])> {
    let len_bytes: [u8; 4] = input.get(..4)?.try_into().ok()?;
    let len = usize::try_from(u32::from_be_bytes(len_bytes)).ok()?;
    let value = input.get(4..4 + len)?;
    Some((value, &input[4 + len..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Generated with `ssh-keygen -t ed25519`; fingerprint from `ssh-keygen -lf`.
    const REAL_KEY: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIJfRd9S9whhVei/oBgXs3or/yRlfz+C6FOe42cnyS6hc target-a";

    #[test]
    fn fingerprint_matches_ssh_keygen() {
        assert_eq!(
            fingerprint(REAL_KEY).unwrap(),
            "SHA256:cSnWz+6o+1TS80Dei7719o2+DbL2IabtDlUnDffAa0M"
        );
        assert!(fingerprint("ssh-ed25519 !!!").is_none());
        assert!(fingerprint("ssh-ed25519").is_none());
    }

    #[test]
    fn fake_keys_parse_like_real_ones() {
        let key = fake_ed25519_public_key("web-1", "deploy@moorline");
        assert!(key.starts_with("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAI"));
        assert!(key.ends_with(" deploy@moorline"));
        assert_eq!(ed25519_key_bytes(&key).map(|k| k.len()), Some(32));
        assert_eq!(ed25519_key_bytes(REAL_KEY).map(|k| k.len()), Some(32));
        assert_ne!(
            fake_ed25519_public_key("a", ""),
            fake_ed25519_public_key("b", "")
        );
        let private = fake_private_key("web-1");
        assert!(private.starts_with("-----BEGIN OPENSSH PRIVATE KEY-----\n"));
        assert!(private.ends_with("-----END OPENSSH PRIVATE KEY-----\n"));
    }
}
