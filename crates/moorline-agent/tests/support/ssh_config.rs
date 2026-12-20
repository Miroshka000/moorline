//! The `ssh` client configuration of the e2e tests: the test key and the testenv's host keys.

use moorline_testkit::env::{Server, TestEnv, TestKey};
use std::path::Path;

/// An ssh config with a copy of the test key that only the owner can read, and known hosts
/// made from the committed host keys.
pub fn ssh_config(env: &TestEnv, dir: &Path) -> std::path::PathBuf {
    let key = dir.join("key");
    std::fs::write(&key, env.private_key(TestKey::Ed25519).expect("test key")).expect("key copy");
    owner_only(&key);
    let mut known = String::new();
    for server in Server::ALL {
        let line = env.host_key(server).expect("host key");
        let key_part: Vec<&str> = line.split_whitespace().take(2).collect();
        known += &format!(
            "[{}]:{} {}\n",
            env.host,
            env.port(server),
            key_part.join(" ")
        );
    }
    let known_hosts = dir.join("known_hosts");
    std::fs::write(&known_hosts, known).expect("known hosts");
    let slashed = |p: &Path| p.to_string_lossy().replace('\\', "/");
    let config = dir.join("config");
    let text = format!(
        "Host *\n  IdentityFile {}\n  IdentitiesOnly yes\n  BatchMode yes\n  StrictHostKeyChecking yes\n  \
         UserKnownHostsFile {}\n  HostKeyAlgorithms ssh-ed25519\n  ConnectTimeout 20\n  LogLevel ERROR\n",
        slashed(&key),
        slashed(&known_hosts),
    );
    std::fs::write(&config, text).expect("ssh config");
    config
}

fn owner_only(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).expect("chmod");
    }
    #[cfg(windows)]
    {
        let user = std::env::var("USERNAME").expect("USERNAME");
        let status = std::process::Command::new("icacls")
            .arg(path)
            .args(["/inheritance:r", "/grant:r", &format!("{user}:F")])
            .output()
            .expect("icacls")
            .status;
        assert!(status.success(), "icacls");
    }
}
