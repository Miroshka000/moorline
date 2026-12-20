//! The real agent against the docker testenv. Sessions go through the system `ssh` client and
//! files through SFTP on `ssh -s sftp` (see `openssh.rs`, `sftp.rs`); hosts, rules, audit,
//! forwards and transfers are the testkit fakes. Run with
//! `MOORLINE_TESTENV_PROJECT=moorline cargo test -p moorline-agent -- --ignored`.

#![allow(dead_code)]

pub mod openssh;
pub mod sftp;

use moorline_agent::{AgentDeps, AgentServiceImpl};
use moorline_api::KResult;
use moorline_api::agent::{AgentMode, CallContext, ToolName, dispatch};
use moorline_api::ids::HostId;
use moorline_api::model::Host;
use moorline_api::ssh::{ConnectOptions, ExecOutput, ExecRequest, SessionManager};
use moorline_testkit::env::{FISH_USER, Server, TCSH_USER, TestEnv, TestKey, USER};
use moorline_testkit::fixtures::Fixtures;
use moorline_testkit::{FakeCore, ScriptedApprover};
use openssh::OpenSsh;
use serde_json::{Value, json};
use sftp::SftpFactory;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

/// Labels of the testenv hosts the agent knows.
pub const TARGET_A: &str = "target-a";
pub const TARGET_B: &str = "target-b";
/// `target-b` as `fishuser` and `tcshuser`; their plain commands reach the login shell as is.
pub const FISH: &str = "target-b-fish";
pub const TCSH: &str = "target-b-tcsh";

pub struct E2e {
    pub env: TestEnv,
    pub fake: FakeCore,
    pub agent: AgentServiceImpl,
    pub approver: Arc<ScriptedApprover>,
    pub sessions: Arc<OpenSsh>,
    pub hosts: Vec<Host>,
    _dir: tempfile::TempDir,
}

impl E2e {
    /// Every testenv host in `Bypass` (Dangerous calls still ask `approver`).
    pub async fn start(approver: ScriptedApprover) -> Self {
        let env = TestEnv::from_env();
        env.wait_ready(Duration::from_secs(60))
            .await
            .expect("the testenv is up: docker compose -f testenv/docker-compose.yml up -d");
        let host = |server: Server, user: &str, label: &str| {
            let mut host = env.host(server, user);
            host.label = label.to_owned();
            host.agent_mode = AgentMode::Bypass;
            host
        };
        let hosts = vec![
            host(Server::TargetA, USER, TARGET_A),
            host(Server::TargetB, USER, TARGET_B),
            host(Server::TargetB, FISH_USER, FISH),
            host(Server::TargetB, TCSH_USER, TCSH),
        ];
        let raw: Vec<HostId> = hosts[2..].iter().map(|h| h.id).collect();
        let mut fixtures = Fixtures::empty();
        fixtures.hosts = hosts.clone();
        let approver = Arc::new(approver);
        let fake = FakeCore::builder()
            .fixtures(fixtures)
            .approver(approver.clone())
            .build();
        let dir = tempfile::tempdir().expect("temp dir");
        let config = ssh_config(&env, dir.path());
        let sessions = Arc::new(OpenSsh::new(config, fake.core.hosts.clone(), raw));
        let agent = AgentServiceImpl::new(AgentDeps {
            hosts: fake.core.hosts.clone(),
            sessions: sessions.clone(),
            fs: Arc::new(SftpFactory::new(sessions.clone())),
            transfers: fake.core.transfers.clone(),
            forwards: fake.core.forwards.clone(),
            audit: fake.core.audit.clone(),
            approver: approver.clone(),
            events: fake.core.events.clone(),
            config_dir: dir.path().join("config"),
            data_dir: dir.path().join("data"),
        });
        Self {
            env,
            fake,
            agent,
            approver,
            sessions,
            hosts,
            _dir: dir,
        }
    }

    /// Calls a tool as the IPC server does.
    pub async fn call(&self, tool: ToolName, params: Value) -> KResult<Value> {
        let cx = CallContext {
            client: "e2e".to_owned(),
        };
        dispatch(&self.agent, &cx, tool, params).await
    }

    pub fn host_id(&self, label: &str) -> HostId {
        self.hosts
            .iter()
            .find(|h| h.label == label)
            .map(|h| h.id)
            .expect("a testenv host")
    }

    /// Runs `command` on `label` outside the agent: for set-up, checks and clean-up.
    pub async fn sh(&self, label: &str, command: &str) -> ExecOutput {
        let lease = self
            .sessions
            .connect(self.host_id(label), ConnectOptions::default())
            .await
            .expect("a session");
        let request = ExecRequest {
            command: command.to_owned(),
            cwd: None,
            env: Default::default(),
            stdin: None,
            timeout_secs: Some(120),
            pty: false,
            max_output_bytes: None,
        };
        self.sessions
            .exec(lease.id, request)
            .await
            .expect("a command over ssh")
    }

    /// Polls `job_status` until the job ends (at most `wait`).
    pub async fn wait_job(&self, job: &Value, wait: Duration) -> Value {
        let deadline = tokio::time::Instant::now() + wait;
        let mut stdout = String::new();
        let mut from = json!(0);
        loop {
            let status = self
                .call(
                    ToolName::JobStatus,
                    json!({"job": job, "stdout_from": from}),
                )
                .await
                .expect("job status");
            stdout.push_str(status["stdout"].as_str().unwrap_or_default());
            from = status["stdout_next"].clone();
            if status["running"] == false {
                let mut done = status;
                done["stdout"] = Value::String(stdout);
                return done;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "the job did not end"
            );
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }
}

/// An ssh config with a copy of the test key that only the owner can read, and known hosts
/// made from the committed host keys.
fn ssh_config(env: &TestEnv, dir: &Path) -> std::path::PathBuf {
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
