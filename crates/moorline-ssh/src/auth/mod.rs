//! Authentication of one hop, in a fixed order: the host's identity → the system agent →
//! default keys → password → keyboard-interactive. Methods the server no longer accepts are
//! skipped; questions (passphrases, passwords, keyboard-interactive prompts) go to
//! `Interaction` and do not spend the connect timeout.

mod agent;
mod ask;
mod attempt;
mod password;
mod publickey;

use crate::client::SshHandle;
use crate::connect::ConnectClock;
use crate::options::SshOptions;
use attempt::Attempt;
use moorline_api::KResult;
use moorline_api::interact::Interaction;
use moorline_api::model::Host;
use moorline_api::store::{IdentityStore, SecretSource};

/// What authentication of one hop needs.
pub(crate) struct AuthContext<'a> {
    pub host: &'a Host,
    pub identities: &'a dyn IdentityStore,
    pub secrets: &'a dyn SecretSource,
    pub interaction: &'a dyn Interaction,
    pub options: &'a SshOptions,
    pub clock: &'a ConnectClock,
    pub initiator: Option<String>,
}

/// Logs `handle` in as `cx.host.username`; `AuthFailed` names what was tried.
pub(crate) async fn authenticate(handle: &mut SshHandle, cx: &AuthContext<'_>) -> KResult<()> {
    let mut attempt = Attempt::new(handle, cx);
    if attempt.none().await? {
        return Ok(());
    }
    if attempt.identity().await?
        || attempt.system_agent(None).await?
        || attempt.default_keys().await?
        || attempt.password().await?
        || attempt.keyboard_interactive().await?
    {
        return Ok(());
    }
    Err(attempt.failure())
}
