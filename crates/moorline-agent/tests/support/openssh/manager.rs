//! `SessionManager` over the system `ssh`: one `ssh` process per command or channel.

use super::*;

#[async_trait]
impl SessionManager for OpenSsh {
    async fn connect(&self, host: HostId, _opts: ConnectOptions) -> KResult<SessionLease> {
        let saved = self.hosts.host(host).await?;
        let mut sessions = self.sessions.lock().unwrap();
        if let Some((id, _)) = sessions.iter().find(|(_, t)| t.host == host) {
            return Ok(SessionLease::new(*id, Arc::new(())));
        }
        let id = SessionId::new();
        let target = Target {
            host,
            address: saved.address,
            port: saved.port,
            user: saved.username,
            raw: self.raw.contains(&host),
        };
        sessions.insert(id, target);
        Ok(SessionLease::new(id, Arc::new(())))
    }

    async fn disconnect(&self, session: SessionId) -> KResult<()> {
        self.sessions.lock().unwrap().remove(&session);
        Ok(())
    }

    fn sessions(&self) -> Vec<SessionInfo> {
        self.sessions
            .lock()
            .unwrap()
            .iter()
            .map(|(id, target)| SessionInfo {
                id: *id,
                host: target.host,
                state: moorline_api::event::SessionState::Connected,
                server_version: None,
                remote_os: None,
                connected_at: None,
            })
            .collect()
    }

    async fn open_shell(&self, _session: SessionId, _pty: PtyRequest) -> KResult<ShellHandle> {
        Err(KError::Unsupported("shells in the e2e harness".into()))
    }

    async fn exec(&self, session: SessionId, req: ExecRequest) -> KResult<ExecOutput> {
        let target = self.target(session)?;
        let started = Instant::now();
        let mut child = self.spawn(&target, &Self::remote_line(&target, &req)?, &[])?;
        let mut stdin = child.stdin.take().expect("piped stdin");
        let input = req.stdin.clone().unwrap_or_default();
        let feed = async move {
            let _unread = stdin.write_all(input.as_bytes()).await;
            drop(stdin);
        };
        let (mut out, mut err) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
        let read = async move {
            let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
            let _ = tokio::join!(out.read_to_end(&mut stdout), err.read_to_end(&mut stderr));
            (stdout, stderr)
        };
        let limit = Duration::from_secs(req.timeout_secs.unwrap_or(600));
        let run = async { tokio::join!(feed, read, child.wait()) };
        let ((), (stdout, stderr), status) =
            tokio::time::timeout(limit, run)
                .await
                .map_err(|_| KError::Timeout {
                    secs: limit.as_secs(),
                })?;
        let status = status.map_err(|e| KError::Connection(e.to_string()))?;
        if status.code() == Some(255) {
            let message = String::from_utf8_lossy(&stderr).trim().to_owned();
            return Err(KError::Connection(format!("ssh: {message}")));
        }
        let cap = req.max_output_bytes.unwrap_or(usize::MAX);
        let text =
            |bytes: &[u8]| String::from_utf8_lossy(&bytes[..bytes.len().min(cap)]).into_owned();
        Ok(ExecOutput {
            exit_code: status.code(),
            signal: None,
            truncated: stdout.len() > cap || stderr.len() > cap,
            stdout: text(&stdout),
            stderr: text(&stderr),
            duration_ms: started.elapsed().as_millis() as u64,
        })
    }

    async fn exec_stream(
        &self,
        session: SessionId,
        command: String,
        _pty: bool,
    ) -> KResult<ExecStream> {
        let target = self.target(session)?;
        let req = ExecRequest {
            command,
            cwd: None,
            env: Default::default(),
            stdin: None,
            timeout_secs: None,
            pty: false,
            max_output_bytes: None,
        };
        let mut child = self.spawn(&target, &Self::remote_line(&target, &req)?, &[])?;
        let stdin = child.stdin.take().expect("piped stdin");
        let stdout = child.stdout.take().expect("piped stdout");
        let stderr = child.stderr.take().expect("piped stderr");
        let (exit_tx, exit) = oneshot::channel();
        let (kill_tx, kill_rx) = oneshot::channel::<()>();
        tokio::spawn(async move {
            let status = tokio::select! {
                status = child.wait() => status.ok().and_then(|s| s.code()),
                _ = kill_rx => {
                    let _ = child.start_kill();
                    let _ = child.wait().await;
                    None
                }
            };
            let _ = exit_tx.send(status);
        });
        Ok(ExecStream {
            stdin: Box::pin(stdin),
            stdout: Box::pin(stdout),
            stderr: Box::pin(stderr),
            exit,
            process: Arc::new(SshProcess(Mutex::new(Some(kill_tx)))),
        })
    }

    async fn open_direct_tcpip(
        &self,
        _session: SessionId,
        _host: String,
        _port: u16,
    ) -> KResult<ChannelIo> {
        Err(KError::Unsupported(
            "direct-tcpip in the e2e harness".into(),
        ))
    }

    async fn open_subsystem(&self, session: SessionId, name: &str) -> KResult<ChannelIo> {
        let target = self.target(session)?;
        let mut child = self
            .command(&target, &["-s"])
            .arg(name)
            .spawn()
            .map_err(|e| KError::Connection(format!("ssh -s: {e}")))?;
        let stdin = child.stdin.take().expect("piped stdin");
        let stdout = child.stdout.take().expect("piped stdout");
        // ssh ends when its stdin closes, that is when the SFTP client drops the channel.
        tokio::spawn(async move {
            let _ = child.wait().await;
        });
        Ok(Box::pin(tokio::io::join(stdout, stdin)))
    }

    async fn request_remote_forward(
        &self,
        _session: SessionId,
        _bind_addr: String,
        _bind_port: u16,
    ) -> KResult<RemoteForwardListener> {
        Err(KError::Unsupported(
            "remote forwards in the e2e harness".into(),
        ))
    }

    async fn cancel_remote_forward(
        &self,
        _session: SessionId,
        _bind_addr: String,
        _bind_port: u16,
    ) -> KResult<()> {
        Err(KError::Unsupported(
            "remote forwards in the e2e harness".into(),
        ))
    }
}
