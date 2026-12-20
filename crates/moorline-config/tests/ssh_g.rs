//! The `~/.ssh/config` import agrees with `ssh -G`, what the system `ssh` itself would use: on a
//! typical config, and on which of ProxyJump and ProxyCommand each host follows.
//!
//! cargo test -p moorline-config --test ssh_g -- --ignored

mod support;

use moorline_api::forward::ForwardKind;
use moorline_api::model::{Host, ProxySpec};
use moorline_config::SshConfigImport;
use std::path::{Path, PathBuf};
use std::process::Command;
use support::{PROXY_ORDER, forward_slashes, home_with, import};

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

/// Address, login, port, keepalive and agent forwarding.
fn assert_endpoint_agrees(g: &[(String, String)], host: &Host) {
    let label = &host.label;
    assert_eq!(values(g, "hostname"), [host.address.as_str()], "{label}");
    assert_eq!(values(g, "user"), [host.username.as_str()], "{label}");
    assert_eq!(values(g, "port"), [host.port.to_string()], "{label}");
    let alive = host.keepalive_secs.unwrap_or(0).to_string();
    assert_eq!(values(g, "serveraliveinterval"), [alive], "{label}");
    let agent = if host.agent_forwarding { "yes" } else { "no" };
    assert_eq!(values(g, "forwardagent"), [agent], "{label}");
}

/// The jump chain (by label) and the proxy command.
fn assert_route_agrees(imported: &SshConfigImport, g: &[(String, String)], host: &Host) {
    let label = &host.label;
    let jumps: Vec<&str> = host
        .jump_hosts
        .iter()
        .map(|id| {
            let jump = imported.preview.hosts.iter().find(|h| h.id == *id);
            jump.unwrap().label.as_str()
        })
        .collect();
    let joined = jumps.join(",");
    let expected_jump = if jumps.is_empty() {
        Vec::new()
    } else {
        vec![joined.as_str()]
    };
    assert_eq!(values(g, "proxyjump"), expected_jump, "{label}");
    let command: Vec<&str> = match &host.proxy {
        Some(ProxySpec::Command { command }) => vec![command.as_str()],
        _ => Vec::new(),
    };
    assert_eq!(values(g, "proxycommand"), command, "{label}");
}

fn assert_keys_agree(imported: &SshConfigImport, home: &Path, g: &[(String, String)], host: &Host) {
    let keys: Vec<String> = values(g, "identityfile")
        .iter()
        .map(|file| {
            let file = file.replace('~', &home.to_string_lossy());
            let path: PathBuf = Path::new(&file).components().collect();
            path.to_string_lossy().into_owned()
        })
        .collect();
    let mut files = imported.identity_files.iter();
    let imported_keys = files.find(|(id, _)| *id == host.id).map(|(_, k)| k.clone());
    assert_eq!(keys, imported_keys.unwrap_or_default(), "{}", host.label);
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

fn assert_forwards_agree(imported: &SshConfigImport, g: &[(String, String)], host: &Host) {
    let of_host = imported.forwards.iter().filter(|(_, f)| f.host == host.id);
    let mut forwards: Vec<(&str, String)> = of_host.map(|(_, f)| forward_line(&f.kind)).collect();
    let mut printed: Vec<(&str, String)> = ["localforward", "remoteforward", "dynamicforward"]
        .iter()
        .flat_map(|key| values(g, key).into_iter().map(|v| (*key, v.to_owned())))
        .collect();
    forwards.sort();
    printed.sort();
    assert_eq!(printed, forwards, "{}", host.label);
}

/// The hosts of the config itself, not the inline hops (`ssh -G` resolves names, not hops).
fn config_hosts(imported: &SshConfigImport) -> impl Iterator<Item = &Host> {
    imported
        .preview
        .hosts
        .iter()
        .filter(|h| !h.label.contains('@'))
}

#[test]
#[ignore = "needs the ssh client"]
fn the_import_agrees_with_ssh_g() {
    let (home, path) = home_with(TYPICAL, &[]);
    let imported = import(home.path(), &path, "nobody");
    let labels: Vec<&str> = imported
        .preview
        .hosts
        .iter()
        .map(|h| h.label.as_str())
        .collect();
    let expected = [
        "ops@gw.corp.example:2200",
        "bastion",
        "app",
        "legacy",
        "web1",
        "web2",
    ];
    assert_eq!(labels, expected);
    for host in config_hosts(&imported) {
        let g = ssh_g(&path, &host.label);
        assert_endpoint_agrees(&g, host);
        assert_route_agrees(&imported, &g, host);
        assert_keys_agree(&imported, home.path(), &g, host);
        assert_forwards_agree(&imported, &g, host);
    }
}

#[test]
#[ignore = "needs the ssh client"]
fn the_proxy_directive_agrees_with_ssh_g() {
    let (home, path) = home_with(PROXY_ORDER, &[]);
    let imported = import(home.path(), &path, "nobody");
    assert_eq!(config_hosts(&imported).count(), 6);
    for host in config_hosts(&imported) {
        assert_route_agrees(&imported, &ssh_g(&path, &host.label), host);
    }
}
