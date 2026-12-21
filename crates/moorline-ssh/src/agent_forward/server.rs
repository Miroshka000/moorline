//! The agent forwarded to one host: lists keys, signs after the user's confirmation, remembers
//! the destination a client binds to, and refuses everything else (adding, removing, locking).

use super::grants::AgentGrants;
use super::keyring::{self, OfferedKey};
use super::protocol::{self, EXTENSION, FAILURE, REQUEST_IDENTITIES, SIGN_REQUEST, SUCCESS};
use super::sign::{self, Signing};
use crate::keys::AskPassphrase;
use crate::options::SystemAgent;
use async_trait::async_trait;
use moorline_api::ids::HostId;
use moorline_api::interact::{AgentSignDecision, AgentSignQuestion, Interaction, PromptQuestion};
use moorline_api::secret::Secret;
use moorline_api::store::{HostStore, IdentityStore, SecretSource};
use russh::keys::signature::Verifier;
use russh::keys::ssh_key::Signature;
use russh::keys::{HashAlg, PublicKey};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::Mutex;

/// What the forwarded agent works with.
pub(crate) struct AgentDeps {
    pub hosts: Arc<dyn HostStore>,
    pub identities: Arc<dyn IdentityStore>,
    pub secrets: Arc<dyn SecretSource>,
    pub interaction: Arc<dyn Interaction>,
    pub system: SystemAgent,
    pub grants: Arc<AgentGrants>,
}

/// Serves `auth-agent@openssh.com` channels of one connection.
pub(crate) struct ForwardedAgent {
    host: HostId,
    deps: AgentDeps,
    /// Set once a shell asked for the agent: before that the server has no business opening
    /// agent channels.
    requested: AtomicBool,
    /// One signature question at a time, so a host cannot flood the user with dialogs.
    asking: Mutex<()>,
}

impl ForwardedAgent {
    pub(crate) fn new(host: HostId, deps: AgentDeps) -> Self {
        Self {
            host,
            deps,
            requested: AtomicBool::new(false),
            asking: Mutex::new(()),
        }
    }

    /// A shell is about to ask the server to forward the agent.
    pub(crate) fn request(&self) {
        self.requested.store(true, Ordering::SeqCst);
    }

    pub(crate) fn requested(&self) -> bool {
        self.requested.load(Ordering::SeqCst)
    }

    /// Answers requests on one forwarded agent channel until the remote client closes it.
    pub(crate) async fn serve<S: AsyncRead + AsyncWrite + Unpin>(self: Arc<Self>, mut stream: S) {
        let mut destination = None;
        while let Ok(frame) = protocol::read_frame(&mut stream).await {
            let reply = self.answer(&frame, &mut destination).await;
            if protocol::write_frame(&mut stream, &reply).await.is_err() {
                break;
            }
        }
    }

    async fn answer(&self, frame: &[u8], destination: &mut Option<String>) -> Vec<u8> {
        match frame.split_first() {
            Some((&REQUEST_IDENTITIES, _)) => self.identities().await,
            Some((&SIGN_REQUEST, body)) => self
                .sign(frame, body, destination.as_deref())
                .await
                .unwrap_or_else(|| vec![FAILURE]),
            Some((&EXTENSION, body)) => match verified_destination(body) {
                Some(bound) => {
                    *destination = Some(bound);
                    vec![SUCCESS]
                }
                None => vec![FAILURE],
            },
            _ => vec![FAILURE],
        }
    }

    async fn identities(&self) -> Vec<u8> {
        let keys = keyring::offered(self.deps.identities.as_ref(), &self.deps.system).await;
        protocol::identities_answer(keys.iter().map(|k| (k.blob.as_slice(), k.comment.as_str())))
    }

    async fn sign(&self, frame: &[u8], body: &[u8], destination: Option<&str>) -> Option<Vec<u8>> {
        let request = protocol::sign_request(body)?;
        let keys = keyring::offered(self.deps.identities.as_ref(), &self.deps.system).await;
        let key = keys.into_iter().find(|k| k.blob == request.blob)?;
        if !self.confirm(&key, destination).await {
            tracing::info!(key = %key.fingerprint, "forwarded agent signature refused");
            return None;
        }
        let ask = Passphrase {
            interaction: self.deps.interaction.as_ref(),
            host: self.host,
        };
        let with = Signing {
            secrets: self.deps.secrets.as_ref(),
            ask: &ask,
            system: &self.deps.system,
        };
        sign::sign(&key, &request, frame, &with).await
    }

    /// The user's answer when `AgentSettings` wants one for this host; refusal when the vault
    /// cannot tell.
    async fn confirm(&self, key: &OfferedKey, destination: Option<&str>) -> bool {
        let hosts = &self.deps.hosts;
        let (Ok(host), Ok(settings)) = (hosts.host(self.host).await, hosts.agent_settings().await)
        else {
            return false;
        };
        if !settings.signature_needs_confirmation(host.agent_mode) {
            return true;
        }
        let _one_question_at_a_time = self.asking.lock().await;
        if self.deps.grants.allowed(self.host, &key.fingerprint) {
            return true;
        }
        let question = AgentSignQuestion {
            forwarding_host: self.host,
            key_label: key.label.clone(),
            key_fingerprint: key.fingerprint.clone(),
            destination: destination.map(str::to_owned),
            agent_can_exec: host.agent_mode.can_run_commands(),
        };
        match self
            .deps
            .interaction
            .confirm_agent_signature(question)
            .await
        {
            AgentSignDecision::Allow => true,
            AgentSignDecision::AllowFor { minutes } => {
                self.deps.grants.allow(self.host, &key.fingerprint, minutes);
                true
            }
            AgentSignDecision::Deny => false,
        }
    }
}

/// The host key fingerprint of a `session-bind@openssh.com` whose signature checks out.
fn verified_destination(body: &[u8]) -> Option<String> {
    let bind = protocol::session_bind(body)?;
    let key = PublicKey::from_bytes(bind.host_key).ok()?;
    let signature = Signature::try_from(bind.signature).ok()?;
    key.key_data().verify(bind.session_id, &signature).ok()?;
    Some(key.fingerprint(HashAlg::Sha256).to_string())
}

/// Passphrase questions of keys used through the forwarded agent.
struct Passphrase<'a> {
    interaction: &'a dyn Interaction,
    host: HostId,
}

#[async_trait]
impl AskPassphrase for Passphrase<'_> {
    async fn passphrase(&self, label: &str) -> Option<Secret> {
        let question = PromptQuestion {
            host: self.host,
            name: format!("Key {label}"),
            instructions: "A program on this host wants to sign with this key.".to_owned(),
            prompts: vec![("Passphrase: ".to_owned(), false)],
            initiator: None,
        };
        self.interaction.prompt(question).await?.into_iter().next()
    }
}
