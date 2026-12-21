//! The system SSH agent: every key and certificate it holds, or one pinned by fingerprint.

use super::attempt::Attempt;
use crate::system_agent;
use moorline_api::KResult;
use russh::MethodKind;
use russh::keys::HashAlg;
use russh::keys::agent::AgentIdentity;
use russh::keys::agent::client::AgentClient;

impl Attempt<'_> {
    /// Tries the agent's identities (only the one with fingerprint `only`, when given), once
    /// per login. An agent that is missing or refuses to sign is no error: the next method
    /// follows.
    pub(super) async fn system_agent(&mut self, only: Option<&str>) -> KResult<bool> {
        if self.agent_done {
            return Ok(false);
        }
        self.agent_done = true;
        let Some(stream) = system_agent::connect(&self.cx.options.system_agent).await else {
            return Ok(false);
        };
        let mut agent = AgentClient::connect(stream);
        let identities = match agent.request_identities().await {
            Ok(identities) => identities,
            Err(error) => {
                tracing::debug!(%error, "the system agent did not list its keys");
                return Ok(false);
            }
        };
        for identity in identities {
            if !self.allows(MethodKind::PublicKey) {
                break;
            }
            let fingerprint = identity
                .public_key()
                .fingerprint(HashAlg::Sha256)
                .to_string();
            if only.is_some_and(|pinned| pinned != fingerprint) {
                continue;
            }
            if self.agent_key(&mut agent, identity).await? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    async fn agent_key(
        &mut self,
        agent: &mut AgentClient<system_agent::AgentStream>,
        identity: AgentIdentity,
    ) -> KResult<bool> {
        let hash = if identity.public_key().algorithm().is_rsa() {
            self.rsa_hash().await
        } else {
            None
        };
        let user = self.user();
        // Signing may wait for a touch or a confirmation on the agent's side.
        let clock = self.cx.clock.clone();
        let result = match identity {
            AgentIdentity::PublicKey { key, .. } => {
                clock
                    .human(
                        self.handle
                            .authenticate_publickey_with(user, key, hash, agent),
                    )
                    .await
            }
            AgentIdentity::Certificate { certificate, .. } => {
                clock
                    .human(self.handle.authenticate_certificate_with(
                        user,
                        certificate,
                        hash,
                        agent,
                    ))
                    .await
            }
        };
        match result {
            Ok(result) => Ok(self.record("publickey", result)),
            Err(error) => {
                tracing::debug!(%error, "the system agent did not sign");
                Ok(false)
            }
        }
    }
}
