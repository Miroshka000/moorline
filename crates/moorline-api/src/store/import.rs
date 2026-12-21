use crate::KResult;
use crate::forward::ForwardSpec;
use crate::ids::HostId;
use crate::model::Host;

/// Import from `~/.ssh/config` (and later other clients). Implemented by `moorline-config`.
pub trait SshConfigImporter: Send + Sync {
    /// Parse without saving: UI shows a preview, user picks what to import.
    fn preview(&self, path: &std::path::Path) -> KResult<ImportPreview>;
}

#[derive(Debug, Clone, Default)]
pub struct ImportPreview {
    pub hosts: Vec<Host>,
    /// Key files referenced by `IdentityFile`, to be added as `IdentityKind::KeyFile`.
    pub key_files: Vec<String>,
    /// Directives we understood but don't support yet (shown to the user).
    pub warnings: Vec<String>,
    /// `LocalForward` / `RemoteForward` / `DynamicForward` of the preview hosts (`host` is an id
    /// from `hosts`), `auto_start` as in `ssh`. Saved with `HostStore::upsert_forward`.
    pub forwards: Vec<ForwardSpec>,
    /// `IdentityFile` paths of each preview host that names any, in the order `ssh` tries them:
    /// the import links the created `KeyFile` identities to `Host::identity`.
    pub identity_files: Vec<(HostId, Vec<String>)>,
}
