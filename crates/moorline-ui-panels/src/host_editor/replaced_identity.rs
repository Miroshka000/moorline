//! A newly typed password replaces the identity the editor made for the old one, so "Keys" does
//! not fill up with old passwords of one host.

use crate::keys::host_uses_identity;
use moorline_api::ids::IdentityId;
use moorline_api::model::{Host, IdentityKind};
use moorline_api::store::IdentityStore;

/// The identity a host used before the save and the labels the editor gives the ones it makes.
pub(super) struct Replaced<'a> {
    pub old: Option<IdentityId>,
    pub labels: &'a [String],
}

/// Deletes each `old` identity the saved `host` no longer uses, if it is a password the editor
/// made (its label) and no other host uses it. The host is already saved, so a failure is only
/// logged: the leftover shows in "Keys" and can be deleted there.
pub(super) async fn forget_replaced(
    identities: &dyn IdentityStore,
    host: &Host,
    others: &[Host],
    replaced: &[Replaced<'_>],
) {
    let unused: Vec<(IdentityId, &[String])> = replaced
        .iter()
        .filter_map(|r| r.old.map(|old| (old, r.labels)))
        .filter(|(old, _)| !used_anywhere(*old, host, others))
        .collect();
    if unused.is_empty() {
        return;
    }
    let all = match identities.identities().await {
        Ok(all) => all,
        Err(error) => {
            tracing::warn!(%error, "a replaced password was kept: identities not read");
            return;
        }
    };
    for (old, labels) in unused {
        let made_here = all.iter().any(|identity| {
            identity.id == old
                && identity.kind == IdentityKind::Password
                && labels.contains(&identity.label)
        });
        if !made_here {
            continue;
        }
        if let Err(error) = identities.delete_identity(old).await {
            tracing::warn!(%error, "a replaced password was kept: delete failed");
        }
    }
}

/// `host` as saved, or any other host, still uses `identity`.
fn used_anywhere(identity: IdentityId, host: &Host, others: &[Host]) -> bool {
    host_uses_identity(host, identity)
        || others
            .iter()
            .filter(|other| other.id != host.id)
            .any(|other| host_uses_identity(other, identity))
}
