//! e2e for the `~/.ssh/config` import against the docker testenv: a config for the testenv is
//! imported, and `ssh` built only from the imported `Host` values (address, port, login, jump
//! chain, key file) reaches every server. `ssh_g.rs` compares the import with `ssh -G`.
//!
//! docker compose -f testenv/docker-compose.yml up -d --build --wait
//! MOORLINE_TESTENV_PROJECT=moorline cargo test -p moorline-config -- --ignored

mod support;

use moorline_api::forward::ForwardKind;
use moorline_api::ids::HostId;
use moorline_api::model::Host;
use moorline_config::SshConfigImport;
use moorline_testkit::env::{Server, TestEnv, TestKey, USER};
use std::path::{Path, PathBuf};
use std::process::Command;
use support::{forward_slashes, home_with, host, import};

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

fn testenv_config(env: &TestEnv) -> String {
    let bastion = env.port(Server::Bastion);
    format!(
        "Host p4-bastion\n    HostName {host}\n    Port {bastion}\n\
         Host p4-target-a\n    HostName target-a\n    ProxyJump p4-bastion\n    LocalForward 18080 nginx:80\n\
         Host p4-target-b\n    HostName target-b\n    ProxyJump {USER}@{host}:{bastion}\n\
         Host *\n    User {USER}\n    IdentityFile ~/.ssh/id_p4\n",
        host = env.host
    )
}

/// `ssh` options that use only the given key and trust only the committed host keys; written as
/// a config file because a jump hands `-F` (not `-i`) to the second `ssh`.
fn client_config(env: &TestEnv, dir: &Path, key: &str) -> PathBuf {
    let mut known = String::new();
    for server in Server::ALL {
        let host_key = env.host_key(server).unwrap();
        known += &format!("[{}]:{} {host_key}\n", env.host, env.port(server));
        known += &format!("{} {host_key}\n", server.name());
    }
    let known_hosts = dir.join("p4_known_hosts");
    std::fs::write(&known_hosts, known).unwrap();
    let config = dir.join("p4_client_config");
    let text = format!(
        "Host *\n  IdentityFile {}\n  IdentitiesOnly yes\n  IdentityAgent none\n  BatchMode yes\n  \
         StrictHostKeyChecking yes\n  UserKnownHostsFile {}\n  HostKeyAlgorithms ssh-ed25519\n  \
         ConnectTimeout 20\n",
        key.replace('\\', "/"),
        forward_slashes(&known_hosts)
    );
    std::fs::write(&config, text).unwrap();
    config
}

/// `user@address:port` of every hop before `host`, outermost first, each jump host's own chain
/// expanded before it.
fn jump_chain(import: &SshConfigImport, host: &Host) -> Vec<String> {
    let find = |id: &HostId| import.preview.hosts.iter().find(|h| h.id == *id).unwrap();
    let mut chain = Vec::new();
    for jump in host.jump_hosts.iter().map(find) {
        chain.extend(jump_chain(import, jump));
        chain.push(format!("{}@{}:{}", jump.username, jump.address, jump.port));
    }
    chain
}

/// The output of `hostname` on `host`, run by an `ssh` built only from the imported values.
fn hostname_of(env: &TestEnv, home: &Path, imported: &SshConfigImport, host: &Host) -> String {
    let mut files = imported.identity_files.iter();
    let (_, keys) = files.find(|(id, _)| *id == host.id).unwrap();
    let config = client_config(env, home, &keys[0]);
    let mut ssh = Command::new("ssh");
    ssh.args(["-F", &forward_slashes(&config)]);
    let chain = jump_chain(imported, host);
    if !chain.is_empty() {
        ssh.args(["-J", &chain.join(",")]);
    }
    let output = ssh
        .args(["-p", &host.port.to_string()])
        .arg(format!("{}@{}", host.username, host.address))
        .arg("hostname")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{}: {stderr}", host.label);
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

#[test]
#[ignore = "needs testenv"]
fn imported_hosts_reach_the_testenv() {
    let env = TestEnv::from_env();
    let key = env.private_key(TestKey::Ed25519).unwrap();
    let (home, path) = home_with(&testenv_config(&env), &[("id_p4", key.as_bytes())]);
    owner_only(&home.path().join(".ssh").join("id_p4"));
    let imported = import(home.path(), &path, "nobody");
    for (label, server) in [
        ("p4-bastion", Server::Bastion),
        ("p4-target-a", Server::TargetA),
        ("p4-target-b", Server::TargetB),
    ] {
        let reached = hostname_of(&env, home.path(), &imported, host(&imported, label));
        assert_eq!(reached, server.name(), "{label}");
    }
    let forward = ForwardKind::Local {
        bind_addr: "localhost".into(),
        bind_port: 18080,
        target_host: "nginx".into(),
        target_port: 80,
    };
    let [(_, saved)] = imported.forwards.as_slice() else {
        panic!("one forward: {:?}", imported.forwards);
    };
    let target_a = host(&imported, "p4-target-a").id;
    assert_eq!((saved.host, &saved.kind), (target_a, &forward));
}
