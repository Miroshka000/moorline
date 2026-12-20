//! Changing the running testenv through `docker compose exec`: network delay and loss with
//! `tc netem`, and dropping every SSH connection of a server. Turn netem off right after a
//! measurement: other tests share the servers.

use super::{Server, TestEnv};
use std::io;
use tokio::process::Command;

impl TestEnv {
    /// Runs `args` in `server`'s container as root; returns stdout.
    pub async fn compose_exec(&self, server: Server, args: &[&str]) -> io::Result<String> {
        let compose_file = self.dir.join("docker-compose.yml");
        let output = Command::new("docker")
            .arg("compose")
            .args(["-p", &self.project])
            .arg("-f")
            .arg(&compose_file)
            .args(["exec", "-T", server.name()])
            .args(args)
            .output()
            .await?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(io::Error::other(format!(
                "{} {args:?}: {}: {stderr}",
                server.name(),
                output.status
            )));
        }
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    /// Applies a netem rule to everything `server` sends, e.g. `"delay 50ms"` or `"loss 100%"`.
    pub async fn set_netem(&self, server: Server, rule: &str) -> io::Result<()> {
        let mut args = vec!["tc", "qdisc", "replace", "dev", "eth0", "root", "netem"];
        args.extend(rule.split_whitespace());
        self.compose_exec(server, &args).await.map(drop)
    }

    /// Removes any netem rule from `server` (no rule is fine).
    pub async fn clear_netem(&self, server: Server) -> io::Result<()> {
        let script = "tc qdisc del dev eth0 root 2>/dev/null || true";
        self.compose_exec(server, &["sh", "-c", script])
            .await
            .map(drop)
    }

    /// Kills every SSH connection of `server` (its `sshd-session` processes); sshd itself keeps
    /// listening, so clients can reconnect. Other tests' sessions on `server` drop too: keep such
    /// a test in a test binary of its own (cargo runs test binaries one at a time).
    pub async fn kill_ssh_sessions(&self, server: Server) -> io::Result<()> {
        let script = "pkill -x sshd-session || true";
        self.compose_exec(server, &["sh", "-c", script])
            .await
            .map(drop)
    }
}
