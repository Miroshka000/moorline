//! e2e against the docker testenv: keys that went through the vault log in to `target-a` with the
//! system `ssh` client, as the vault returns them (a key kept with its passphrase is decrypted
//! with that stored passphrase first). Covers imported OpenSSH, PKCS#8, PPK and encrypted
//! traditional PEM keys, the passphrase-protected key, the testenv certificate, and a generated
//! key signed by the testenv user CA. Nothing is changed on the servers.
//!
//! docker compose -f testenv/docker-compose.yml up -d --build --wait
//! MOORLINE_TESTENV_PROJECT=moorline cargo test -p moorline-vault -- --ignored

mod support;

use moorline_api::ids::IdentityId;
use moorline_api::model::IdentityKind;
use moorline_api::secret::SecretBytes;
use moorline_testkit::env::{Server, TestEnv, TestKey, USER};
use std::path::{Path, PathBuf};
use std::process::Command;
use support::ppk::ppk_v3;
use support::{TestVault, secret};

const SERVER: Server = Server::TargetA;
const MARKER: &str = "p4-vault-e2e";

fn forward_slashes(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// The ssh client refuses keys others may read; git keeps no file modes.
fn owner_only(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    #[cfg(windows)]
    {
        let user = std::env::var("USERNAME").unwrap();
        let status = Command::new("icacls")
            .arg(path)
            .args(["/inheritance:r", "/grant:r", &format!("{user}:F")])
            .output()
            .unwrap()
            .status;
        assert!(status.success(), "icacls");
    }
}

/// A temp folder with an empty ssh config and known hosts from the committed host key.
struct Ssh {
    dir: tempfile::TempDir,
    config: PathBuf,
    known_hosts: PathBuf,
}

impl Ssh {
    fn new(env: &TestEnv) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        std::fs::write(&config, "").unwrap();
        let known_hosts = dir.path().join("known_hosts");
        let host_key = env.host_key(SERVER).unwrap();
        let line = format!("[{}]:{} {host_key}\n", env.host, env.port(SERVER));
        std::fs::write(&known_hosts, line).unwrap();
        Self {
            dir,
            config,
            known_hosts,
        }
    }

    /// A new owner-only file holding `text`.
    fn private_file(&self, name: &str, text: &[u8]) -> PathBuf {
        let path = self.dir.path().join(name);
        std::fs::write(&path, text).unwrap();
        owner_only(&path);
        path
    }

    /// Logs in with `key` (and `certificate`) only and runs `echo`; fails the test otherwise.
    fn login(&self, env: &TestEnv, key: &Path, certificate: Option<&Path>) {
        let output = self.ssh(env, key, certificate).output().unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "ssh with {}: {stderr}",
            key.display()
        );
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), MARKER);
    }

    /// The server refuses `key` alone: nothing else (agent, default keys) logs in.
    fn refused(&self, env: &TestEnv, key: &Path) {
        let output = self.ssh(env, key, None).output().unwrap();
        assert!(
            !output.status.success(),
            "ssh with {} alone got in",
            key.display()
        );
    }

    fn ssh(&self, env: &TestEnv, key: &Path, certificate: Option<&Path>) -> Command {
        let mut ssh = Command::new("ssh");
        ssh.args(["-F", &forward_slashes(&self.config)])
            .args(["-i", &forward_slashes(key)])
            .arg("-o")
            .arg(format!(
                "UserKnownHostsFile={}",
                forward_slashes(&self.known_hosts)
            ));
        if let Some(certificate) = certificate {
            ssh.arg("-o")
                .arg(format!("CertificateFile={}", forward_slashes(certificate)));
        }
        for option in [
            "IdentitiesOnly=yes",
            "IdentityAgent=none",
            "BatchMode=yes",
            "PreferredAuthentications=publickey",
            "StrictHostKeyChecking=yes",
            "HostKeyAlgorithms=ssh-ed25519",
            "ConnectTimeout=20",
        ] {
            ssh.args(["-o", option]);
        }
        ssh.args(["-p", &env.port(SERVER).to_string()])
            .arg(format!("{USER}@{}", env.host))
            .args(["echo", MARKER]);
        ssh
    }
}

fn stored_key() -> IdentityKind {
    IdentityKind::StoredKey {
        public_key: String::new(),
        has_passphrase: false,
    }
}

async fn add(
    tv: &TestVault,
    kind: IdentityKind,
    key: &[u8],
    passphrase: Option<&str>,
) -> IdentityId {
    let key = Some(SecretBytes::new(key.to_vec()));
    let added = tv
        .parts
        .identities
        .add_identity("e2e".into(), kind, key, passphrase.map(secret));
    added.await.unwrap()
}

/// The stored private key for the ssh client: the bytes the vault returns, as they are. Only a
/// key stored with its passphrase is decrypted first, with that passphrase (the way
/// `moorline-ssh` reads it), since `BatchMode` ssh cannot ask for one.
async fn usable_key(tv: &TestVault, id: IdentityId) -> Vec<u8> {
    let stored = tv.parts.secrets.private_key(id).await.unwrap();
    let Some(passphrase) = tv.parts.secrets.secret(id).await.unwrap() else {
        return stored.expose().to_vec();
    };
    let text = String::from_utf8(stored.expose().to_vec()).unwrap();
    let key = russh::keys::decode_secret_key(&text, Some(passphrase.expose())).unwrap();
    let openssh = key.to_openssh(russh::keys::ssh_key::LineEnding::LF);
    openssh.unwrap().as_bytes().to_vec()
}

fn decoded(env: &TestEnv, key: TestKey) -> russh::keys::PrivateKey {
    russh::keys::decode_secret_key(&env.private_key(key).unwrap(), None).unwrap()
}

/// The testenv RSA key as `ssh-keygen -m PEM` writes it with a passphrase: traditional PEM under
/// AES-128-CBC.
fn traditional_pem(env: &TestEnv, ssh: &Ssh, passphrase: &str) -> Vec<u8> {
    let rsa = env.private_key(TestKey::Rsa).unwrap();
    let file = ssh.private_file("rsa-pem", rsa.as_bytes());
    let output = Command::new("ssh-keygen")
        .args(["-q", "-p", "-m", "PEM", "-P", "", "-N", passphrase, "-f"])
        .arg(forward_slashes(&file))
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "ssh-keygen -p -m PEM: {stderr}");
    let pem = std::fs::read(&file).unwrap();
    assert!(String::from_utf8_lossy(&pem).contains("DEK-Info: AES-128-CBC,"));
    pem
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn imported_keys_log_in_as_stored() {
    let (env, tv) = (TestEnv::from_env(), TestVault::unlocked().await);
    let ssh = Ssh::new(&env);
    let mut pkcs8 = Vec::new();
    russh::keys::encode_pkcs8_pem(&decoded(&env, TestKey::Rsa), &mut pkcs8).unwrap();
    let ppk = ppk_v3(&decoded(&env, TestKey::Ed25519), MARKER, Some("p4-e2e-ppk"));
    let pem = traditional_pem(&env, &ssh, "p4-e2e-pem");
    let passphrase = env.passphrase().unwrap();
    let cases: [(&str, Vec<u8>, Option<&str>); 5] = [
        (
            "openssh",
            env.private_key(TestKey::Ed25519).unwrap().into_bytes(),
            None,
        ),
        ("pkcs8-rsa", pkcs8, None),
        ("ppk-encrypted", ppk.into_bytes(), Some("p4-e2e-ppk")),
        ("pem-rsa-encrypted", pem, Some("p4-e2e-pem")),
        (
            "openssh-passphrase",
            env.private_key(TestKey::Ed25519Passphrase)
                .unwrap()
                .into_bytes(),
            Some(&passphrase),
        ),
    ];
    for (name, key, passphrase) in cases {
        let id = add(&tv, stored_key(), &key, passphrase).await;
        let file = ssh.private_file(name, &usable_key(&tv, id).await);
        ssh.login(&env, &file, None);
    }
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn the_testenv_certificate_logs_in_as_stored() {
    let (env, tv) = (TestEnv::from_env(), TestVault::unlocked().await);
    let ssh = Ssh::new(&env);
    let kind = IdentityKind::Certificate {
        public_key: String::new(),
        certificate: env.certificate().unwrap(),
    };
    let key = env.private_key(TestKey::Certificate).unwrap();
    let id = add(&tv, kind, key.as_bytes(), None).await;
    let IdentityKind::Certificate { certificate, .. } = listed(&tv, id).await else {
        panic!("a certificate identity");
    };
    let key_file = ssh.private_file("cert-key", &usable_key(&tv, id).await);
    let cert_file = ssh.private_file("cert-key-cert.pub", certificate.as_bytes());
    ssh.login(&env, &key_file, Some(&cert_file));
}

async fn listed(tv: &TestVault, id: IdentityId) -> IdentityKind {
    let all = tv.parts.identities.identities().await.unwrap();
    all.into_iter().find(|i| i.id == id).unwrap().kind
}

/// Signs `public_key` with the testenv user CA for [`USER`]; returns the certificate text.
fn sign_with_test_ca(env: &TestEnv, ssh: &Ssh, public_key: &str) -> String {
    let ca_text = std::fs::read(env.dir().join("keys").join("user_ca")).unwrap();
    let ca = ssh.private_file("user_ca", &ca_text);
    let public = ssh.dir.path().join("generated.pub");
    std::fs::write(&public, format!("{public_key}\n")).unwrap();
    let output = Command::new("ssh-keygen")
        .args([
            "-q",
            "-s",
            &forward_slashes(&ca),
            "-I",
            MARKER,
            "-n",
            USER,
            "-V",
            "-5m:+30m",
        ])
        .arg(forward_slashes(&public))
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "ssh-keygen -s: {stderr}");
    std::fs::read_to_string(ssh.dir.path().join("generated-cert.pub")).unwrap()
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn a_generated_key_logs_in_with_a_certificate_from_the_test_ca() {
    let (env, tv) = (TestEnv::from_env(), TestVault::unlocked().await);
    let ssh = Ssh::new(&env);
    let identities = &tv.parts.identities;
    let (generated, public_key) = identities.generate_key(MARKER.into()).await.unwrap();
    let certificate = sign_with_test_ca(&env, &ssh, &public_key);

    let private = tv.parts.secrets.private_key(generated).await.unwrap();
    let kind = IdentityKind::Certificate {
        public_key: public_key.clone(),
        certificate,
    };
    let id = add(&tv, kind, private.expose(), None).await;
    let IdentityKind::Certificate { certificate, .. } = listed(&tv, id).await else {
        panic!("a certificate identity");
    };
    // Not next to `generated-cert.pub`: ssh would pick that certificate up by itself.
    let key_file = ssh.private_file("stored-key", &usable_key(&tv, id).await);
    ssh.refused(&env, &key_file);
    let cert_file = ssh.private_file("stored-certificate.pub", certificate.as_bytes());
    ssh.login(&env, &key_file, Some(&cert_file));
}
