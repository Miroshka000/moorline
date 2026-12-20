//! Channels of a fake session. Every channel ends when its connection drops (the epoch changes).

use super::ExecContext;
use super::session_manager::{Inner, unknown};
use super::shell::{LineRunner, ShellSpec, spawn_shell};
use super::stream::{FakeProcess, PIPE_BYTES, cut, run_stream};
use crate::sync::locked;
use moorline_api::ids::SessionId;
use moorline_api::model::Host;
use moorline_api::ssh::{
    ChannelIo, ExecOutput, ExecRequest, ExecStream, IncomingForward, RemoteForwardListener,
    ShellHandle,
};
use moorline_api::{KError, KResult};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::DuplexStream;
use tokio::sync::{mpsc, oneshot};

/// Incoming connections a remote forward queues.
const FORWARD_BACKLOG: usize = 16;

pub(super) fn context(host: &Host, req: Option<&ExecRequest>) -> ExecContext {
    ExecContext {
        hostname: host.label.clone(),
        user: host.username.clone(),
        home: format!("/home/{}", host.username),
        cwd: req
            .and_then(|r| r.cwd.as_ref())
            .map(|cwd| cwd.as_str().to_owned()),
        env: req
            .map(|r| {
                r.env
                    .iter()
                    .map(|(k, v)| (k.as_str().to_owned(), v.clone()))
                    .collect()
            })
            .unwrap_or_default(),
        stdin: req.and_then(|r| r.stdin.clone()),
    }
}

impl Inner {
    pub(super) async fn exec(&self, session: SessionId, req: ExecRequest) -> KResult<ExecOutput> {
        let (host, mut epoch) = self.live(session)?;
        let canned = self
            .deps
            .exec
            .run(Some(host.id), &req.command, &context(&host, Some(&req)));
        let started = Instant::now();
        let limit = req.timeout_secs.map(Duration::from_secs);
        let wait = limit.map_or(canned.duration, |limit| canned.duration.min(limit));
        tokio::select! {
            () = tokio::time::sleep(wait) => {}
            _ = epoch.changed() => return Err(KError::Disconnected),
        }
        if let Some(secs) = req
            .timeout_secs
            .filter(|&secs| canned.duration > Duration::from_secs(secs))
        {
            return Err(KError::Timeout { secs });
        }
        let (stdout, cut_out) = cut(canned.stdout, req.max_output_bytes);
        let (stderr, cut_err) = cut(canned.stderr, req.max_output_bytes);
        Ok(ExecOutput {
            exit_code: Some(canned.exit_code),
            signal: None,
            stdout,
            stderr,
            truncated: cut_out || cut_err,
            duration_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        })
    }

    pub(super) fn exec_stream(&self, session: SessionId, command: &str) -> KResult<ExecStream> {
        let (host, mut epoch) = self.live(session)?;
        let canned = (command.trim() != "cat").then(|| {
            self.deps
                .exec
                .run(Some(host.id), command, &context(&host, None))
        });
        let (stdin_ours, stdin) = tokio::io::duplex(PIPE_BYTES);
        let (stdout_ours, stdout) = tokio::io::duplex(PIPE_BYTES);
        let (stderr_ours, stderr) = tokio::io::duplex(PIPE_BYTES);
        let (exit_tx, exit) = oneshot::channel();
        let process = Arc::new(FakeProcess::default());
        let killed = Arc::clone(&process);
        tokio::spawn(async move {
            let status = tokio::select! {
                status = run_stream(canned, stdin_ours, stdout_ours, stderr_ours) => status,
                () = killed.notify.notified() => None,
                _ = epoch.changed() => None,
            };
            let _nobody_waits = exit_tx.send(status);
        });
        Ok(ExecStream {
            stdin: Box::pin(stdin),
            stdout: Box::pin(stdout),
            stderr: Box::pin(stderr),
            exit,
            process,
        })
    }

    pub(super) fn open_shell(&self, session: SessionId) -> KResult<ShellHandle> {
        let (host, epoch) = self.live(session)?;
        let exec = self.deps.exec.clone();
        let cx = context(&host, None);
        let host_id = host.id;
        let run: LineRunner = Arc::new(move |line| exec.run(Some(host_id), line, &cx));
        Ok(spawn_shell(ShellSpec {
            session: Some(session),
            banner: format!("Linux {} 6.12.48-1-amd64 x86_64\r\n\r\n", host.label),
            prompt: format!("{}@{}:~$ ", host.username, host.label),
            run,
            epoch: Some(epoch),
        }))
    }

    /// Every direct-tcpip channel of a fake session is an echo server.
    pub(super) fn open_direct_tcpip(&self, session: SessionId) -> KResult<ChannelIo> {
        let (_, mut epoch) = self.live(session)?;
        let (ours, theirs) = tokio::io::duplex(PIPE_BYTES);
        tokio::spawn(async move {
            let (mut reader, mut writer) = tokio::io::split(ours);
            tokio::select! {
                _ = tokio::io::copy(&mut reader, &mut writer) => {}
                _ = epoch.changed() => {}
            }
        });
        Ok(Box::pin(theirs))
    }

    pub(super) fn request_remote_forward(
        &self,
        session: SessionId,
        bind_addr: String,
        bind_port: u16,
    ) -> KResult<RemoteForwardListener> {
        self.live(session)?;
        let mut state = locked(&self.state);
        let bound_port = if bind_port == 0 {
            state.next_port += 1;
            state.next_port
        } else {
            bind_port
        };
        let key = (session, bind_addr, bound_port);
        if state.remote_forwards.contains_key(&key) {
            return Err(KError::Conflict(format!(
                "port {bound_port} is already forwarded"
            )));
        }
        let (tx, incoming) = mpsc::channel(FORWARD_BACKLOG);
        state.remote_forwards.insert(key, tx);
        Ok(RemoteForwardListener {
            bound_port,
            incoming,
        })
    }

    pub(super) fn cancel_remote_forward(
        &self,
        session: SessionId,
        bind_addr: String,
        bind_port: u16,
    ) -> KResult<()> {
        locked(&self.state)
            .remote_forwards
            .remove(&(session, bind_addr, bind_port))
            .map(drop)
            .ok_or_else(|| KError::NotFound(format!("remote forward on port {bind_port}")))
    }

    /// Test hook: a connection arrives on a remote forward; returns the far end of it.
    pub(super) async fn connect_remote_forward(
        &self,
        session: SessionId,
        bind_addr: String,
        bind_port: u16,
    ) -> KResult<DuplexStream> {
        let sender = locked(&self.state)
            .remote_forwards
            .get(&(session, bind_addr, bind_port))
            .cloned()
            .ok_or_else(|| unknown(session))?;
        let (ours, theirs) = tokio::io::duplex(PIPE_BYTES);
        let incoming = IncomingForward {
            originator: "127.0.0.1".to_owned(),
            originator_port: 50_000,
            io: Box::pin(ours),
        };
        sender
            .send(incoming)
            .await
            .map_err(|_| KError::Disconnected)?;
        Ok(theirs)
    }
}
