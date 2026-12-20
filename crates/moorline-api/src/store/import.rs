use crate::KResult;
use crate::model::Host;

/// Import from `~/.ssh/config` (and later other clients). Implemented by `moorline-config`.
pub trait SshConfigImporter: Send + Sync {
    /// Parse without saving: UI shows a preview, user picks what to import.
    fn preview(&self, path: &std::path::Path) -> KResult<ImportPreview>;
}

#[derive(Debug, Clone)]
pub struct ImportPreview {
    pub hosts: Vec<Host>,
    /// Key files referenced by `IdentityFile`, to be added as `IdentityKind::KeyFile`.
    pub key_files: Vec<String>,
    /// Directives we understood but don't support yet (shown to the user).
    pub warnings: Vec<String>,
}
