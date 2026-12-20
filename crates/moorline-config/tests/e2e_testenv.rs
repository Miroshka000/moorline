//! e2e for the `~/.ssh/config` import with the system `ssh` client:
//! - a config for the docker testenv is imported, and `ssh` built only from the imported
//!   `Host` values (address, port, login, jump chain, key file) reaches every server;
//! - the import agrees with `ssh -G` on a typical config (what `ssh` itself would use).
//!
//! docker compose -f testenv/docker-compose.yml up -d --build --wait
//! MOORLINE_TESTENV_PROJECT=moorline cargo test -p moorline-config -- --ignored

use moorline_api::forward::ForwardKind;
use moorline_api::ids::HostId;
use moorline_api::model::{Host, ProxySpec};
use moorline_config::{OpenSshConfigImporter, SshConfigImport};
use moorline_testkit::env::{Server, TestEnv, TestKey, USER};
use std::path::{Path, PathBuf};
use std::process::Command;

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

/// A home folder with `.ssh/config` and the test key as `.ssh/id_p4`.
fn home_with_config(env: &TestEnv, config: &str) -> (tempfile::TempDir, PathBuf) {
    let home = tempfile::tempdir().unwrap();
    let ssh_dir = home.path().join(".ssh");
    std::fs::create_dir_all(&ssh_dir).unwrap();
    let key = ssh_dir.join("id_p4");
    std::fs::write(&key, env.private_key(TestKey::Ed25519).unwrap()).unwrap();
    owner_only(&key);
    let path = ssh_dir.join("config");
    std::fs::write(&path, config).unwrap();
    (home, path)
}

fn import(home: &Path, path: &Path) -> SshConfigImport {
    let importer = OpenSshConfigImporter::new()
        .with_home_dir(home)
        .with_local_user("nobody");
    importer.import(path).unwrap()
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

#[test]
#[ignore = "needs testenv"]
fn imported_hosts_reach_the_testenv() {
    let env = TestEnv::from_env();
    let (home, path) = home_with_config(&env, &testenv_config(&env));
    let imported = import(home.path(), &path);
    for (label, server) in [
        ("p4-bastion", Server::Bastion),
        ("p4-target-a", Server::TargetA),
        ("p4-target-b", Server::TargetB),
    ] {
        let host = imported
            .preview
            .hosts
            .iter()
            .find(|h| h.label == label)
            .unwrap();
        let (_, keys) = imported
            .identity_files
            .iter()
            .find(|(id, _)| *id == host.id)
            .unwrap();
        let config = client_config(&env, home.path(), &keys[0]);
        let mut ssh = Command::new("ssh");
        ssh.args(["-F", &forward_slashes(&config)]);
        let chain = jump_chain(&imported, host);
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
        assert!(output.status.success(), "{label}: {stderr}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout).trim(),
            server.name(),
            "{label}"
        );
    }
    let target_a = imported
        .preview
        .hosts
        .iter()
        .find(|h| h.label == "p4-target-a")
        .unwrap();
    let forward = ForwardKind::Local {
        bind_addr: "localhost".into(),
        bind_port: 18080,
        target_host: "nginx".into(),
        target_port: 80,
    };
    assert_eq!(imported.forwards.len(), 1);
    assert_eq!(
        (imported.forwards[0].1.host, &imported.forwards[0].1.kind),
        (target_a.id, &forward)
    );
}

const TYPICAL: &str = "\
Host app
    HostName app.internal
    User deploy
    ProxyJump ops@gw.corp.example:2200,bastion
    IdentityFile ~/.ssh/id_app
    LocalForward 8080 localhost:80
    LocalForward 127.0.0.1:5433 db.internal:5432
    DynamicForward 1080
    RemoteForward 9000 localhost:3000
    SetEnv APP_ENV=staging
    ForwardAgent yes
Host bastion
    HostName bastion.example.net
    Port 2222
    ServerAliveInterval 15
Host legacy
    ProxyCommand ssh -W %h:%p bastion
Host web1 web2
    HostName %h.example.com
Host *.internal
    Port 2201
Host *
    User fallback
    ServerAliveInterval 60
    IdentityFile ~/.ssh/id_default
";

/// `ssh -G` for `alias`: every `key value` line (keys repeat, so a list).
fn ssh_g(config: &Path, alias: &str) -> Vec<(String, String)> {
    let output = Command::new("ssh")
        .args(["-G", "-F", &forward_slashes(config), alias])
        .output()
        .unwrap();
    assert!(output.status.success(), "ssh -G {alias}");
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.split_once(' '))
        .map(|(key, value)| (key.to_owned(), value.to_owned()))
        .collect()
}

fn values<'a>(lines: &'a [(String, String)], key: &str) -> Vec<&'a str> {
    lines
        .iter()
        .filter(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
        .collect()
}

/// A forward as `ssh -G` prints it (`[127.0.0.1]:5433 [db.internal]:5432`).
fn forward_line(kind: &ForwardKind) -> (&'static str, String) {
    let listen = |bind: &str, port: u16| match bind {
        "localhost" => port.to_string(),
        bind => format!("[{bind}]:{port}"),
    };
    match kind {
        ForwardKind::Local {
            bind_addr,
            bind_port,
            target_host,
            target_port,
        } => (
            "localforward",
            format!(
                "{} [{target_host}]:{target_port}",
                listen(bind_addr, *bind_port)
            ),
        ),
        ForwardKind::Remote {
            bind_addr,
            bind_port,
            target_host,
            target_port,
        } => (
            "remoteforward",
            format!(
                "{} [{target_host}]:{target_port}",
                listen(bind_addr, *bind_port)
            ),
        ),
        ForwardKind::Dynamic {
            bind_addr,
            bind_port,
        } => ("dynamicforward", listen(bind_addr, *bind_port)),
    }
}

fn assert_agrees(imported: &SshConfigImport, home: &Path, config: &Path, host: &Host) {
    let g = ssh_g(config, &host.label);
    let label = &host.label;
    assert_eq!(values(&g, "hostname"), [host.address.as_str()], "{label}");
    assert_eq!(values(&g, "user"), [host.username.as_str()], "{label}");
    assert_eq!(values(&g, "port"), [host.port.to_string()], "{label}");
    let alive = host.keepalive_secs.unwrap_or(0).to_string();
    assert_eq!(values(&g, "serveraliveinterval"), [alive], "{label}");
    let agent = if host.agent_forwarding { "yes" } else { "no" };
    assert_eq!(values(&g, "forwardagent"), [agent], "{label}");
    let jumps: Vec<&str> = host
        .jump_hosts
        .iter()
        .map(|id| {
            imported
                .preview
                .hosts
                .iter()
                .find(|h| h.id == *id)
                .unwrap()
                .label
                .as_str()
        })
        .collect();
    let expected_jump = if jumps.is_empty() {
        Vec::new()
    } else {
        vec![jumps.join(",")]
    };
    assert_eq!(values(&g, "proxyjump"), expected_jump, "{label}");
    let command = match &host.proxy {
        Some(ProxySpec::Command { command }) => vec![command.as_str()],
        _ => Vec::new(),
    };
    assert_eq!(values(&g, "proxycommand"), command, "{label}");
    let keys: Vec<String> = values(&g, "identityfile")
        .iter()
        .map(|file| {
            let file = file.replace('~', &home.to_string_lossy());
            Path::new(&file)
                .components()
                .collect::<PathBuf>()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    let imported_keys = imported
        .identity_files
        .iter()
        .find(|(id, _)| *id == host.id);
    assert_eq!(
        keys,
        imported_keys.map(|(_, k)| k.clone()).unwrap_or_default(),
        "{label}"
    );
    let mut forwards: Vec<(&str, String)> = imported
        .forwards
        .iter()
        .filter(|(_, f)| f.host == host.id)
        .map(|(_, f)| forward_line(&f.kind))
        .collect();
    let mut printed: Vec<(&str, String)> = ["localforward", "remoteforward", "dynamicforward"]
        .iter()
        .flat_map(|key| values(&g, key).into_iter().map(|v| (*key, v.to_owned())))
        .collect();
    forwards.sort();
    printed.sort();
    assert_eq!(printed, forwards, "{label}");
}

#[test]
#[ignore = "needs the ssh client"]
fn the_import_agrees_with_ssh_g() {
    let env = TestEnv::from_env();
    let (home, path) = home_with_config(&env, TYPICAL);
    let imported = import(home.path(), &path);
    let labels: Vec<&str> = imported
        .preview
        .hosts
        .iter()
        .map(|h| h.label.as_str())
        .collect();
    assert_eq!(
        labels,
        [
            "ops@gw.corp.example:2200",
            "bastion",
            "app",
            "legacy",
            "web1",
            "web2"
        ]
    );
    for host in imported
        .preview
        .hosts
        .iter()
        .filter(|h| !h.label.contains('@'))
    {
        assert_agrees(&imported, home.path(), &path, host);
    }
}
