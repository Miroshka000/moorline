//! Connecting a fake session: reuse, scripted failures, the host key check and the password
//! prompt, with the same `SessionState` events as a real connection.

use super::session_manager::{Inner, Session};
use crate::fixtures::host_public_key;
use crate::ssh_keys::fingerprint;
use crate::sync::locked;
use chrono::Utc;
use moorline_api::event::SessionState;
use moorline_api::ids::{HostId, SessionId};
use moorline_api::interact::{HostKeyDecision, HostKeyQuestion, PromptQuestion};
use moorline_api::model::{Host, KnownHost};
use moorline_api::ssh::{ConnectOptions, SessionInfo, SessionLease};
use moorline_api::{KError, KResult};
use std::sync::{Arc, Weak};
use tokio::sync::watch;

/// `server_version` of every fake session.
pub const FAKE_SERVER_VERSION: &str = "SSH-2.0-OpenSSH_10.0p2 Debian-7 (moorline fake)";
const FAKE_REMOTE_OS: &str = "Debian GNU/Linux 13 (trixie)";
const HOST_KEY_TYPE: &str = "ssh-ed25519";

impl Inner {
    pub(super) async fn connect(
        self: &Arc<Self>,
        host_id: HostId,
        opts: ConnectOptions,
    ) -> KResult<SessionLease> {
        let host = self.deps.hosts.host(host_id).await?;
        if opts.reuse
            && let Some(session) = self.reusable(host_id)
        {
            return self.lease(session);
        }
        if let Some(error) = locked(&self.state).failures.remove(&host_id) {
            return Err(error);
        }
        let session = self.open_session(&host, opts.reuse);
        let via_jump = host.jump_hosts.first().copied();
        self.set_state(session, host_id, SessionState::Connecting { via_jump });
        if let Err(error) = self.handshake(&host, session, opts.initiator).await {
            self.end(session, Some(error.to_string()));
            return Err(error);
        }
        if let Some(entry) = locked(&self.state).sessions.get_mut(&session) {
            entry.info.connected_at = Some(Utc::now());
        }
        self.set_state(session, host_id, SessionState::Connected);
        self.lease(session)
    }

    fn reusable(&self, host: HostId) -> Option<SessionId> {
        locked(&self.state)
            .sessions
            .values()
            .find(|s| s.shared && s.host.id == host && s.info.state == SessionState::Connected)
            .map(|s| s.info.id)
    }

    fn open_session(&self, host: &Host, shared: bool) -> SessionId {
        let id = SessionId::new();
        let session = Session {
            info: SessionInfo {
                id,
                host: host.id,
                state: SessionState::Connecting { via_jump: None },
                server_version: Some(FAKE_SERVER_VERSION.to_owned()),
                remote_os: Some(FAKE_REMOTE_OS.to_owned()),
                connected_at: None,
            },
            host: host.clone(),
            shared,
            hold: Weak::new(),
            epoch: watch::channel(0).0,
        };
        locked(&self.state).sessions.insert(id, session);
        id
    }

    async fn handshake(
        &self,
        host: &Host,
        session: SessionId,
        initiator: Option<String>,
    ) -> KResult<()> {
        self.check_host_key(host, initiator.clone()).await?;
        self.set_state(session, host.id, SessionState::Authenticating);
        self.authenticate(host, initiator).await
    }

    /// A key not in `KnownHosts`, or a different one, goes to `Interaction::confirm_host_key`.
    async fn check_host_key(&self, host: &Host, initiator: Option<String>) -> KResult<()> {
        let public_key = host_public_key(host);
        let presented = fingerprint(&public_key).unwrap_or_default();
        let endpoint = format!("{}:{}", host.address, host.port);
        let known = self
            .deps
            .known_hosts
            .lookup(Some(host.id), &endpoint)
            .await?;
        if known.iter().any(|entry| entry.fingerprint == presented) {
            return Ok(());
        }
        let question = HostKeyQuestion {
            host: host.id,
            endpoint: endpoint.clone(),
            key_type: HOST_KEY_TYPE.to_owned(),
            fingerprint: presented.clone(),
            changed_from: known.first().map(|entry| entry.fingerprint.clone()),
            initiator,
        };
        match self.deps.interaction.confirm_host_key(question).await {
            HostKeyDecision::TrustOnce => Ok(()),
            HostKeyDecision::Reject => Err(KError::HostKeyRejected {
                host: host.label.clone(),
            }),
            HostKeyDecision::TrustAndSave => {
                let entry = KnownHost {
                    host: Some(host.id),
                    endpoint,
                    key_type: HOST_KEY_TYPE.to_owned(),
                    fingerprint: presented,
                    public_key,
                    first_seen: Utc::now(),
                };
                self.deps.known_hosts.save(entry).await
            }
        }
    }

    /// Hosts with an identity log in silently; the rest ask for a password (any answer works).
    async fn authenticate(&self, host: &Host, initiator: Option<String>) -> KResult<()> {
        if host.identity.is_some() {
            return Ok(());
        }
        let question = PromptQuestion {
            host: host.id,
            name: format!("{}@{}", host.username, host.address),
            instructions: String::new(),
            prompts: vec![("Password: ".to_owned(), false)],
            initiator,
        };
        match self.deps.interaction.prompt(question).await {
            Some(answers) if !answers.is_empty() => Ok(()),
            _ => Err(KError::AuthFailed(
                "the password prompt was cancelled".into(),
            )),
        }
    }
}
