use moorline_api::KResult;
use moorline_api::ids::IdentityId;
use moorline_api::secret::Secret;
use moorline_api::store::SecretSource;
use std::sync::Arc;

/// The passwords and passphrases of the vault, for the person at the screen: the key manager
/// reads one when it is asked to show or copy it. Only the window gets this; the `Core`, and so
/// the agents, have no way to it. Private keys cannot be read here at all.
#[derive(Clone)]
pub struct SavedPasswords(Arc<dyn SecretSource>);

impl SavedPasswords {
    /// The passwords of the vault behind `source`.
    pub fn new(source: Arc<dyn SecretSource>) -> Self {
        Self(source)
    }

    /// The password of identity `id` or the passphrase of its key; `None` when none was saved.
    pub(super) async fn read(&self, id: IdentityId) -> KResult<Option<Secret>> {
        self.0.secret(id).await
    }
}
