//! e2e against the docker testenv: the docker panel's exact command lines, sent through a real
//! login shell (bash, fish and tcsh) by the `ssh` client, and its parser over real Docker output.
//!
//! docker compose -f testenv/docker-compose.yml -p moorline up -d --build --wait
//! MOORLINE_TESTENV_PROJECT=moorline cargo test -p moorline-ui-panels -- --ignored

use moorline_api::agent::ContainerAction;
use moorline_api::shell::{DockerName, command_line};
use moorline_testkit::env::{
    DOCKER_CONTAINER, DOCKER_IMAGE, FISH_USER, Server, TCSH_USER, TestEnv, TestKey, USER,
};
use moorline_ui_panels::docker::{command, parse};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The ssh client with a private copy of the test key and the committed host keys.
struct Ssh {
    _dir: tempfile::TempDir,
    config: PathBuf,
    env: TestEnv,
}

/// What a command printed and how it ended.
struct Ran {
    ok: bool,
    stdout: String,
    stderr: String,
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

impl Ssh {
    fn new() -> Self {
        let env = TestEnv::from_env();
        let dir = tempfile::tempdir().unwrap();
        let key = dir.path().join("key");
        std::fs::write(&key, env.private_key(TestKey::Ed25519).unwrap()).unwrap();
        owner_only(&key);
        let known: String = Server::ALL
            .iter()
            .map(|server| {
                let host_key = env.host_key(*server).unwrap();
                let key: Vec<&str> = host_key.split_whitespace().take(2).collect();
                format!("[{}]:{} {}\n", env.host, env.port(*server), key.join(" "))
            })
            .collect();
        let known_hosts = dir.path().join("known_hosts");
        std::fs::write(&known_hosts, known).unwrap();
        let config = dir.path().join("config");
        let text = format!(
            "Host *\n  IdentityFile {}\n  IdentitiesOnly yes\n  BatchMode yes\n  StrictHostKeyChecking yes\n  \
             UserKnownHostsFile {}\n  HostKeyAlgorithms ssh-ed25519\n  ConnectTimeout 20\n",
            forward_slashes(&key),
            forward_slashes(&known_hosts),
        );
        std::fs::write(&config, text).unwrap();
        Self {
            _dir: dir,
            config,
            env,
        }
    }

    /// Runs `line` as `user` on `server`: the login shell reads it, as with SSH `exec`.
    fn run(&self, server: Server, user: &str, line: &str) -> Ran {
        let output = Command::new("ssh")
            .args(["-F", &forward_slashes(&self.config)])
            .args(["-p", &self.env.port(server).to_string()])
            .arg(format!("{user}@{}", self.env.host))
            .arg(line)
            .output()
            .unwrap();
        Ran {
            ok: output.status.success(),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }

    fn ok(&self, server: Server, user: &str, line: &str) -> String {
        let ran = self.run(server, user, line);
        assert!(ran.ok, "{user}@{}: {line}\n{}", server.name(), ran.stderr);
        ran.stdout
    }
}

/// A container of this test on target-a, removed again when the test ends (even on failure).
struct OwnContainer<'a> {
    ssh: &'a Ssh,
    name: DockerName,
}

impl<'a> OwnContainer<'a> {
    fn start(ssh: &'a Ssh) -> Self {
        let name = DockerName::new(format!("p10-e2e-{}", std::process::id())).unwrap();
        let run = command_line([
            "docker",
            "run",
            "-d",
            "--name",
            name.as_str(),
            DOCKER_IMAGE,
            "sleep",
            "600",
        ]);
        ssh.ok(Server::TargetA, USER, &run.unwrap());
        Self { ssh, name }
    }

    fn state(&self) -> Option<String> {
        let listed = self
            .ssh
            .ok(Server::TargetA, USER, &command::list_containers().unwrap());
        parse::containers(&listed)
            .unwrap()
            .into_iter()
            .find(|c| c.name == self.name.as_str())
            .map(|c| c.state)
    }

    fn act(&self, action: ContainerAction) {
        let line = command::container_action(&action, &self.name).unwrap();
        self.ssh.ok(Server::TargetA, USER, &line);
    }
}

impl Drop for OwnContainer<'_> {
    fn drop(&mut self) {
        let remove = command_line(["docker", "rm", "-f", self.name.as_str()]).unwrap();
        // Cleanup of a container that may already be gone: its result does not matter.
        let _gone = self.ssh.run(Server::TargetA, USER, &remove);
    }
}

#[test]
#[ignore = "needs testenv"]
fn the_panel_lists_real_containers_images_and_logs() {
    let ssh = Ssh::new();
    let containers =
        parse::containers(&ssh.ok(Server::TargetA, USER, &command::list_containers().unwrap()))
            .unwrap();
    let ticker = containers
        .iter()
        .find(|c| c.name == DOCKER_CONTAINER)
        .unwrap_or_else(|| panic!("no {DOCKER_CONTAINER} in {containers:?}"));
    assert_eq!(
        (ticker.image.as_str(), ticker.state.as_str()),
        (DOCKER_IMAGE, "running")
    );
    let images =
        parse::images(&ssh.ok(Server::TargetA, USER, &command::list_images().unwrap())).unwrap();
    assert!(
        images
            .iter()
            .any(|i| parse::image_reference(i) == DOCKER_IMAGE),
        "{images:?}"
    );
    let name = DockerName::new(DOCKER_CONTAINER).unwrap();
    let logs = ssh.ok(Server::TargetA, USER, &command::logs(&name, 5).unwrap());
    let lines: Vec<&str> = logs.lines().collect();
    assert!(!lines.is_empty() && lines.len() <= 5, "{logs}");
    assert!(lines.iter().all(|line| line.starts_with("tick ")), "{logs}");
}

#[test]
#[ignore = "needs testenv"]
fn container_actions_change_a_real_container() {
    let ssh = Ssh::new();
    let own = OwnContainer::start(&ssh);
    assert_eq!(own.state().as_deref(), Some("running"));
    own.act(ContainerAction::Pause);
    assert_eq!(own.state().as_deref(), Some("paused"));
    own.act(ContainerAction::Unpause);
    own.act(ContainerAction::Restart);
    assert_eq!(own.state().as_deref(), Some("running"));
    own.act(ContainerAction::Stop);
    assert_eq!(own.state().as_deref(), Some("exited"));
    own.act(ContainerAction::Start);
    assert_eq!(own.state().as_deref(), Some("running"));
    own.act(ContainerAction::Stop);
    own.act(ContainerAction::Remove);
    assert_eq!(own.state(), None);
}

#[test]
#[ignore = "needs testenv"]
fn fish_and_tcsh_read_the_command_lines_like_sh() {
    let ssh = Ssh::new();
    let missing = DockerName::new("p10-no-such-container").unwrap();
    for user in [FISH_USER, TCSH_USER] {
        let listed = ssh.ok(Server::TargetB, user, &command::list_containers().unwrap());
        assert!(parse::containers(&listed).is_ok(), "{user}: {listed}");
        let images = ssh.ok(Server::TargetB, user, &command::list_images().unwrap());
        assert!(parse::images(&images).is_ok(), "{user}: {images}");
        // The logs script reaches `sh` intact: docker itself answers about the container name.
        let logs = ssh.run(Server::TargetB, user, &command::logs(&missing, 5).unwrap());
        assert!(!logs.ok, "{user}");
        assert!(
            logs.stdout.contains("p10-no-such-container"),
            "{user}: {} / {}",
            logs.stdout,
            logs.stderr
        );
    }
}
