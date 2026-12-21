//! The system SSH agent: every key and certificate it holds, or one pinned by fingerprint.

use super::attempt::Attempt;
use crate::system_agent;
use moorline_api::{KError, KResult};
use russh::MethodKind;
use russh::keys::HashAlg;
use russh::keys::agent::AgentIdentity;
use russh::keys::agent::client::{AgentClient, AgentStream};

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
        let Some(identities) = listed(&mut agent).await else {
            return Ok(false);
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
        let handle = &mut self.handle;
        let login = async move {
            match identity {
                AgentIdentity::PublicKey { key, .. } => {
                    handle
                        .authenticate_publickey_with(user, key, hash, agent)
                        .await
                }
                AgentIdentity::Certificate { certificate, .. } => {
                    handle
                        .authenticate_certificate_with(user, certificate, hash, agent)
                        .await
                }
            }
        };
        // Signing may wait for a touch or a confirmation on the agent's side, which does not
        // spend the connect budget; an agent that never answers still ends the connect.
        let waited = tokio::time::timeout(system_agent::SIGN_TIMEOUT, self.cx.clock.human(login));
        let Ok(result) = waited.await else {
            return Err(KError::Timeout {
                secs: system_agent::SIGN_TIMEOUT.as_secs(),
            });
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

/// The agent's keys; `None` (logged) when it fails or does not answer within
/// [`system_agent::LIST_TIMEOUT`].
async fn listed<S: AgentStream + Unpin>(agent: &mut AgentClient<S>) -> Option<Vec<AgentIdentity>> {
    match tokio::time::timeout(system_agent::LIST_TIMEOUT, agent.request_identities()).await {
        Ok(Ok(identities)) => Some(identities),
        Ok(Err(error)) => {
            tracing::debug!(%error, "the system agent did not list its keys");
            None
        }
        Err(_) => {
            tracing::debug!("the system agent did not list its keys in time");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn an_agent_that_never_lists_its_keys_counts_as_none() {
        let (ours, _silent_agent) = tokio::io::duplex(1024);
        let mut agent = AgentClient::connect(ours);
        assert!(listed(&mut agent).await.is_none());
    }
}
