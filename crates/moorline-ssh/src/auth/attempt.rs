//! State of one authentication: methods the server still accepts, what was tried, the RSA hash
//! the server wants, and the stored password once the identity gave one.

use super::AuthContext;
use crate::client::SshHandle;
use crate::error::connect_error;
use moorline_api::secret::Secret;
use moorline_api::{KError, KResult};
use russh::client::AuthResult;
use russh::keys::{Certificate, HashAlg, PrivateKey, PrivateKeyWithHashAlg};
use russh::{MethodKind, MethodSet};
use std::collections::BTreeSet;
use std::sync::Arc;

pub(super) struct Attempt<'a> {
    pub(super) handle: &'a mut SshHandle,
    pub(super) cx: &'a AuthContext<'a>,
    /// What the server still accepts; `None` until its first answer.
    accepted: Option<MethodSet>,
    rsa_hash: Option<Option<HashAlg>>,
    pub(super) stored_password: Option<Secret>,
    pub(super) agent_done: bool,
    tried: BTreeSet<&'static str>,
}

impl<'a> Attempt<'a> {
    pub(super) fn new(handle: &'a mut SshHandle, cx: &'a AuthContext<'a>) -> Self {
        Self {
            handle,
            cx,
            accepted: None,
            rsa_hash: None,
            stored_password: None,
            agent_done: false,
            tried: BTreeSet::new(),
        }
    }

    pub(super) fn user(&self) -> String {
        self.cx.host.username.clone()
    }

    pub(super) fn allows(&self, method: MethodKind) -> bool {
        self.accepted.as_ref().is_none_or(|m| m.contains(&method))
    }

    /// Takes the server's answer; `true` once logged in.
    pub(super) fn record(&mut self, method: &'static str, result: AuthResult) -> bool {
        self.tried.insert(method);
        match result {
            AuthResult::Success => true,
            AuthResult::Failure {
                remaining_methods, ..
            } => {
                self.accepted = Some(remaining_methods);
                false
            }
        }
    }

    /// The `none` method: logs in on open servers and learns what the server accepts.
    pub(super) async fn none(&mut self) -> KResult<bool> {
        let result = self
            .handle
            .authenticate_none(self.user())
            .await
            .map_err(connect_error)?;
        let done = self.record("none", result);
        self.tried.remove("none");
        Ok(done)
    }

    /// The signature hash for RSA keys: the best the server announces, SHA-256 when it says
    /// nothing (every server since OpenSSH 7.2 takes it).
    pub(super) async fn rsa_hash(&mut self) -> Option<HashAlg> {
        if let Some(known) = self.rsa_hash {
            return known;
        }
        let best = match self.handle.best_supported_rsa_hash().await {
            Ok(Some(best)) => best,
            Ok(None) | Err(_) => Some(HashAlg::Sha256),
        };
        self.rsa_hash = Some(best);
        best
    }

    async fn with_hash(&mut self, key: PrivateKey) -> PrivateKeyWithHashAlg {
        let hash = if key.algorithm().is_rsa() {
            self.rsa_hash().await
        } else {
            None
        };
        PrivateKeyWithHashAlg::new(Arc::new(key), hash)
    }

    pub(super) async fn key(&mut self, key: PrivateKey) -> KResult<bool> {
        if !self.allows(MethodKind::PublicKey) {
            return Ok(false);
        }
        let key = self.with_hash(key).await;
        let result = self
            .handle
            .authenticate_publickey(self.user(), key)
            .await
            .map_err(connect_error)?;
        Ok(self.record("publickey", result))
    }

    pub(super) async fn certificate(
        &mut self,
        key: PrivateKey,
        cert: Certificate,
    ) -> KResult<bool> {
        if !self.allows(MethodKind::PublicKey) {
            return Ok(false);
        }
        let key = self.with_hash(key).await;
        let result = self
            .handle
            .authenticate_openssh_cert(self.user(), key, cert)
            .await
            .map_err(connect_error)?;
        Ok(self.record("publickey", result))
    }

    /// The error once every method failed.
    pub(super) fn failure(&self) -> KError {
        let tried = if self.tried.is_empty() {
            "nothing could be tried".to_owned()
        } else {
            format!(
                "tried {}",
                Vec::from_iter(self.tried.iter().copied()).join(", ")
            )
        };
        let accepted = self.accepted.as_ref().map_or_else(String::new, |methods| {
            let names: Vec<&str> = methods.iter().map(<&str>::from).collect();
            format!("; the server accepts {}", names.join(", "))
        });
        KError::AuthFailed(format!(
            "{}@{}: {tried}{accepted}",
            self.cx.host.username, self.cx.host.label
        ))
    }
}
