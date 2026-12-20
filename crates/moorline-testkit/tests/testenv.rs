//! e2e against the docker testenv: the three servers are up, `ssh -p` logs in with the test key
//! (host keys checked), the bastion jumps, the targets have docker, the systemd stub and the
//! extra shells, and the netem and session-kill helpers work. Needs the `ssh` client.
//!
//! docker compose -f testenv/docker-compose.yml up -d --build --wait
//! cargo test -p moorline-testkit -- --ignored

use moorline_testkit::env::{
    ACTIVE_UNIT, DOCKER_CONTAINER, FISH_USER, NGINX_MARKER, Server, TCSH_USER, TestEnv, TestKey,
    USER,
};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use tokio::io::AsyncReadExt;

const READY: Duration = Duration::from_secs(120);
/// Name of the bastion in the generated ssh config.
const BASTION_ALIAS: &str = "testenv-bastion";

/// An ssh config with a copy of the test key that only the owner can read (the client refuses
/// anything looser) and known hosts made from the committed host keys.
struct Ssh {
    _dir: tempfile::TempDir,
    config: PathBuf,
}

fn forward_slashes(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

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

fn ssh_setup(env: &TestEnv) -> Ssh {
    let dir = tempfile::tempdir().unwrap();
    let key = dir.path().join("key");
    std::fs::write(&key, env.private_key(TestKey::Ed25519).unwrap()).unwrap();
    owner_only(&key);
    let mut known = String::new();
    for server in Server::ALL {
        let host_key = env.host_key(server).unwrap();
        let key_part: Vec<&str> = host_key.split_whitespace().take(2).collect();
        known += &format!(
            "[{}]:{} {}\n",
            env.host,
            env.port(server),
            key_part.join(" ")
        );
        known += &format!("{} {}\n", server.name(), key_part.join(" "));
    }
    let known_hosts = dir.path().join("known_hosts");
    std::fs::write(&known_hosts, known).unwrap();
    let config = dir.path().join("config");
    let text = format!(
        "Host *\n  IdentityFile {}\n  IdentitiesOnly yes\n  BatchMode yes\n  StrictHostKeyChecking yes\n  \
         UserKnownHostsFile {}\n  HostKeyAlgorithms ssh-ed25519\n  ConnectTimeout 20\n\
         Host {BASTION_ALIAS}\n  HostName {}\n  Port {}\n  User {USER}\n",
        forward_slashes(&key),
        forward_slashes(&known_hosts),
        env.host,
        env.port(Server::Bastion),
    );
    std::fs::write(&config, text).unwrap();
    Ssh { _dir: dir, config }
}

impl Ssh {
    /// Runs `command` over `ssh` and returns its trimmed stdout; fails the test on an error.
    fn run(&self, args: &[&str], command: &str) -> String {
        // A jump hands `-F` to a second ssh, and Windows OpenSSH drops backslashes on the way.
        let config = forward_slashes(&self.config);
        let output = Command::new("ssh")
            .args(["-F", &config])
            .args(args)
            .arg(command)
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "ssh {args:?} {command}: {stderr}");
        String::from_utf8_lossy(&output.stdout).trim().to_owned()
    }

    /// `ssh -p <port> <user>@<host> <command>`.
    fn on(&self, env: &TestEnv, server: Server, user: &str, command: &str) -> String {
        let port = env.port(server).to_string();
        self.run(&["-p", &port, &format!("{user}@{}", env.host)], command)
    }
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn servers_answer_with_openssh_banners() {
    let env = TestEnv::from_env();
    env.wait_ready(READY).await.unwrap();
    for server in Server::ALL {
        let banner = env.banner(server).await.unwrap();
        assert!(
            banner.starts_with("SSH-2.0-OpenSSH"),
            "{}: {banner}",
            server.name()
        );
    }
}

#[test]
#[ignore = "needs testenv"]
fn the_test_key_logs_in_to_every_server() {
    let env = TestEnv::from_env();
    let ssh = ssh_setup(&env);
    for server in Server::ALL {
        assert_eq!(ssh.on(&env, server, USER, "hostname"), server.name());
    }
}

#[test]
#[ignore = "needs testenv"]
fn the_bastion_jumps_to_the_targets_by_their_network_names() {
    let env = TestEnv::from_env();
    let ssh = ssh_setup(&env);
    for target in [Server::TargetA, Server::TargetB] {
        let name = ssh.run(
            &["-J", BASTION_ALIAS, &format!("{USER}@{}", target.name())],
            "hostname",
        );
        assert_eq!(name, target.name());
    }
}

#[test]
#[ignore = "needs testenv"]
fn targets_have_docker_the_systemd_stub_nginx_and_extra_shells() {
    let env = TestEnv::from_env();
    let ssh = ssh_setup(&env);
    let containers = ssh.on(
        &env,
        Server::TargetA,
        USER,
        "docker ps --format '{{.Names}}'",
    );
    assert!(
        containers.lines().any(|name| name == DOCKER_CONTAINER),
        "{containers}"
    );
    assert_eq!(
        ssh.on(
            &env,
            Server::TargetA,
            USER,
            &format!("systemctl is-active {ACTIVE_UNIT}")
        ),
        "active"
    );
    let page = ssh.on(&env, Server::TargetA, USER, "curl -s http://nginx/");
    assert!(page.contains(NGINX_MARKER), "{page}");
    assert_eq!(
        ssh.on(&env, Server::TargetA, USER, "sudo -n id -un"),
        "root"
    );
    assert!(
        !ssh.on(&env, Server::TargetB, FISH_USER, "echo $version")
            .is_empty(),
        "fish answers"
    );
    assert!(
        !ssh.on(&env, Server::TargetB, TCSH_USER, "echo $tcsh")
            .is_empty(),
        "tcsh answers"
    );
    assert_eq!(
        ssh.on(
            &env,
            Server::Bastion,
            USER,
            "command -v docker systemctl || echo none"
        ),
        "none"
    );
}

async fn banner_time(env: &TestEnv, server: Server) -> Duration {
    let started = Instant::now();
    env.banner(server).await.unwrap();
    started.elapsed()
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn netem_delays_a_server_until_cleared() {
    let env = TestEnv::from_env();
    env.set_netem(Server::TargetB, "delay 100ms").await.unwrap();
    let delayed = banner_time(&env, Server::TargetB).await;
    env.clear_netem(Server::TargetB).await.unwrap();
    let cleared = banner_time(&env, Server::TargetB).await;
    assert!(
        delayed >= Duration::from_millis(150),
        "delayed: {delayed:?}"
    );
    assert!(cleared < Duration::from_millis(150), "cleared: {cleared:?}");
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn killing_ssh_sessions_drops_open_connections() {
    let env = TestEnv::from_env();
    let mut stream = tokio::net::TcpStream::connect((env.host.as_str(), env.port(Server::TargetA)))
        .await
        .unwrap();
    let mut banner = [0u8; 8];
    stream.read_exact(&mut banner).await.unwrap();
    assert_eq!(&banner, b"SSH-2.0-");
    env.kill_ssh_sessions(Server::TargetA).await.unwrap();
    let mut rest = Vec::new();
    let closed = tokio::time::timeout(Duration::from_secs(10), stream.read_to_end(&mut rest)).await;
    assert!(closed.is_ok(), "the connection was not dropped");
    assert!(
        env.banner(Server::TargetA)
            .await
            .unwrap()
            .starts_with("SSH-2.0-"),
        "sshd still listens"
    );
}
