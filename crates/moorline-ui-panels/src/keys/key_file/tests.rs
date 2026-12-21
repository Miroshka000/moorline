use super::*;
use std::path::PathBuf;

/// The committed test keys of the docker testenv (TEST-ONLY keys).
fn testenv_key(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../testenv/keys")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn public_half(name: &str) -> String {
    without_comment(&testenv_key(&format!("{name}.pub")))
}

#[test]
fn openssh_keys_give_their_public_half_without_decrypting() {
    for (name, encrypted) in [
        ("id_ed25519", false),
        ("id_rsa", false),
        ("id_ed25519_passphrase", true),
        ("id_cert", false),
    ] {
        let info = inspect(&testenv_key(name)).unwrap();
        assert_eq!(info.format, KeyFormat::OpenSsh, "{name}");
        assert_eq!(info.encrypted, encrypted, "{name}");
        assert_eq!(info.public_key.unwrap(), public_half(name), "{name}");
    }
}

#[test]
fn windows_line_endings_and_a_bom_are_fine() {
    let text = format!(
        "\u{feff}{}",
        testenv_key("id_ed25519").replace('\n', "\r\n")
    );
    let info = inspect(&text).unwrap();
    assert_eq!(info.public_key.unwrap(), public_half("id_ed25519"));
}

#[test]
fn ppk_files_carry_the_public_key_and_comment() {
    let line = testenv_key("id_ed25519.pub");
    let blob = line.split_whitespace().nth(1).unwrap();
    let ppk = format!(
        "PuTTY-User-Key-File-3: ssh-ed25519\nEncryption: aes256-cbc\nComment: work laptop\n\
         Public-Lines: 1\n{blob}\nKey-Derivation: Argon2id\nPrivate-Lines: 1\nAAAA\nPrivate-MAC: 00\n"
    );
    let info = inspect(&ppk).unwrap();
    assert_eq!(info.format, KeyFormat::Ppk);
    assert!(info.encrypted);
    assert_eq!(
        info.public_key.unwrap(),
        format!("ssh-ed25519 {blob} work laptop")
    );
}

#[test]
fn pem_keys_are_recognised_but_need_their_pub_file() {
    let plain = "-----BEGIN RSA PRIVATE KEY-----\nMIIEow==\n-----END RSA PRIVATE KEY-----\n";
    let info = inspect(plain).unwrap();
    assert_eq!(info.format, KeyFormat::Pem);
    assert!(!info.encrypted && info.public_key.is_none());
    let legacy = "-----BEGIN RSA PRIVATE KEY-----\nProc-Type: 4,ENCRYPTED\nDEK-Info: AES-128-CBC,00\n\nAA==\n-----END RSA PRIVATE KEY-----";
    assert!(inspect(legacy).unwrap().encrypted);
    let pkcs8 = "-----BEGIN ENCRYPTED PRIVATE KEY-----\nAA==\n-----END ENCRYPTED PRIVATE KEY-----";
    assert!(inspect(pkcs8).unwrap().encrypted);
}

#[test]
fn other_files_are_not_keys() {
    assert_eq!(inspect("hello"), Err(KeyFileError::NotAKey));
    assert_eq!(
        inspect(&testenv_key("id_ed25519.pub")),
        Err(KeyFileError::NotAKey)
    );
    let broken = format!("{OPENSSH_BEGIN}\nbm90IGEga2V5\n{OPENSSH_END}\n");
    assert_eq!(inspect(&broken), Err(KeyFileError::Damaged));
}

#[test]
fn pub_files_and_fingerprints_match_ssh_keygen() {
    let line = public_key_line(&testenv_key("id_ed25519.pub")).unwrap();
    assert!(line.ends_with("tester@moorline-testenv"));
    // `ssh-keygen -lf testenv/keys/hostkeys/target-a/ssh_host_ed25519_key.pub`
    let host_key = testenv_key("hostkeys/target-a/ssh_host_ed25519_key.pub");
    assert_eq!(
        fingerprint(&host_key).unwrap(),
        "SHA256:cSnWz+6o+1TS80Dei7719o2+DbL2IabtDlUnDffAa0M"
    );
    let cert = public_key_line(&testenv_key("id_cert-cert.pub")).unwrap();
    assert!(cert.starts_with("ssh-ed25519-cert-v01@openssh.com "));
    assert_eq!(public_key_line("ssh-ed25519 bm90IGEga2V5"), None);
    assert_eq!(public_key_line("# only a comment\n"), None);
}
