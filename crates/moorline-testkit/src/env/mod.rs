//! The docker testenv (`testenv/docker-compose.yml`, see `testenv/README.md`): where its servers
//! listen, the test users and keys, and helpers to add network delay or drop SSH connections.
//! Settings come from the environment, with the compose file's defaults:
//! `MOORLINE_TESTENV_HOST` (127.0.0.1), `MOORLINE_TESTENV_{BASTION,TARGET_A,TARGET_B}_PORT`
//! (2221–2223), `MOORLINE_TESTENV_PROJECT` (moorline-testenv), `MOORLINE_TESTENV_DIR`.

mod control;
mod keys;

pub use control::Netem;
pub use keys::TestKey;

use crate::fixtures::new_host;
use moorline_api::ids::HostId;
use moorline_api::model::Host;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::net::TcpStream;

/// The test user on every server (bash): key, password and certificate log it in.
pub const USER: &str = "tester";
/// Users on `target-b` with fish and tcsh as login shell (same keys and password).
pub const FISH_USER: &str = "fishuser";
pub const TCSH_USER: &str = "tcshuser";
/// SSH port of every server inside the testenv network.
pub const INTERNAL_SSH_PORT: u16 = 22;
/// nginx inside the network (for `-L` and SOCKS tests) and a word its page contains.
pub const NGINX_HOST: &str = "nginx";
pub const NGINX_PORT: u16 = 80;
pub const NGINX_MARKER: &str = "moorline-testenv-nginx";
/// On `target-a`: an image made offline and a container printing `tick N` every 2 s.
pub const DOCKER_IMAGE: &str = "testenv/busybox:1";
pub const DOCKER_CONTAINER: &str = "ticker";
/// A compose project on `target-a` that uses only [`DOCKER_IMAGE`].
pub const COMPOSE_DIR: &str = "/srv/compose-demo";
/// A 500-line log file on every server.
pub const APP_LOG: &str = "/var/log/app/app.log";
/// systemctl stub units on the targets: one running, one stopped.
pub const ACTIVE_UNIT: &str = "nginx.service";
pub const INACTIVE_UNIT: &str = "app.service";

/// One SSH server of the testenv.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Server {
    /// Jump host: no docker, no systemd.
    Bastion,
    /// docker (with `ticker`), systemctl stub, passwordless sudo.
    TargetA,
    /// Empty docker, systemctl stub, the fish and tcsh users.
    TargetB,
}

impl Server {
    pub const ALL: [Server; 3] = [Server::Bastion, Server::TargetA, Server::TargetB];

    /// The compose service name, which is also the hostname inside the network.
    pub fn name(self) -> &'static str {
        match self {
            Server::Bastion => "bastion",
            Server::TargetA => "target-a",
            Server::TargetB => "target-b",
        }
    }

    fn port_variable(self) -> &'static str {
        match self {
            Server::Bastion => "MOORLINE_TESTENV_BASTION_PORT",
            Server::TargetA => "MOORLINE_TESTENV_TARGET_A_PORT",
            Server::TargetB => "MOORLINE_TESTENV_TARGET_B_PORT",
        }
    }

    fn default_port(self) -> u16 {
        match self {
            Server::Bastion => 2221,
            Server::TargetA => 2222,
            Server::TargetB => 2223,
        }
    }
}

/// Where the testenv is and how to reach it.
#[derive(Debug, Clone)]
pub struct TestEnv {
    /// Address the ports are published on.
    pub host: String,
    /// Compose project name (`docker compose -p`).
    pub project: String,
    dir: PathBuf,
    ports: [u16; 3],
}

impl TestEnv {
    pub fn from_env() -> Self {
        let var = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
        let ports = Server::ALL.map(|s| {
            var(s.port_variable())
                .and_then(|p| p.parse().ok())
                .unwrap_or(s.default_port())
        });
        let dir = var("MOORLINE_TESTENV_DIR").map_or_else(
            || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testenv"),
            PathBuf::from,
        );
        Self {
            host: var("MOORLINE_TESTENV_HOST").unwrap_or_else(|| "127.0.0.1".to_owned()),
            project: var("MOORLINE_TESTENV_PROJECT")
                .unwrap_or_else(|| "moorline-testenv".to_owned()),
            dir,
            ports,
        }
    }

    /// The `testenv/` folder.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The port `server` is published on.
    pub fn port(&self, server: Server) -> u16 {
        let index = Server::ALL.iter().position(|s| *s == server).unwrap_or(0);
        self.ports[index]
    }

    /// A host that connects straight to `server` as `user` (fresh id, mode `Ask`, no identity).
    pub fn host(&self, server: Server, user: &str) -> Host {
        let mut host = new_host(server.name(), &self.host);
        host.port = self.port(server);
        host.username = user.to_owned();
        host.agent_mode = moorline_api::agent::AgentMode::Ask;
        host
    }

    /// A host that reaches `server` by its network name through `jump` (e.g. the bastion).
    pub fn host_behind(&self, server: Server, user: &str, jump: HostId) -> Host {
        let mut host = self.host(server, user);
        host.label = format!("{} via jump", server.name());
        host.address = server.name().to_owned();
        host.port = INTERNAL_SSH_PORT;
        host.jump_hosts = vec![jump];
        host
    }

    /// Waits until every server answers with an OpenSSH banner.
    pub async fn wait_ready(&self, timeout: Duration) -> std::io::Result<()> {
        let deadline = tokio::time::Instant::now() + timeout;
        for server in Server::ALL {
            loop {
                match self.banner(server).await {
                    Ok(banner) if banner.starts_with("SSH-2.0-") => break,
                    Ok(_) | Err(_) if tokio::time::Instant::now() < deadline => {
                        tokio::time::sleep(Duration::from_millis(250)).await;
                    }
                    Ok(banner) => {
                        return Err(std::io::Error::other(format!(
                            "{}: banner {banner:?}",
                            server.name()
                        )));
                    }
                    Err(error) => return Err(error),
                }
            }
        }
        Ok(())
    }

    /// The first line `server` sends.
    pub async fn banner(&self, server: Server) -> std::io::Result<String> {
        let mut stream = TcpStream::connect((self.host.as_str(), self.port(server))).await?;
        let mut line = Vec::new();
        let mut byte = [0u8; 1];
        while line.len() < 255 && stream.read(&mut byte).await? == 1 && byte[0] != b'\n' {
            line.push(byte[0]);
        }
        Ok(String::from_utf8_lossy(&line).trim_end().to_owned())
    }
}
