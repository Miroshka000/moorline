use moorline_api::forward::ForwardSpec;
use moorline_api::ids::{ForwardId, HostId};
use moorline_api::store::ImportPreview;

/// Everything a config yields; forwards keep the ids the importer gave them.
#[derive(Debug, Clone)]
pub struct SshConfigImport {
    /// Hosts (jump hosts first), all key files and the warnings.
    pub preview: ImportPreview,
    /// `LocalForward`, `RemoteForward` and `DynamicForward` of the preview hosts; they start with
    /// their host, as in `ssh`.
    pub forwards: Vec<(ForwardId, ForwardSpec)>,
    /// `IdentityFile` paths of each preview host that names any, in the order `ssh` tries them.
    pub identity_files: Vec<(HostId, Vec<String>)>,
}

impl SshConfigImport {
    /// The preview with the forwards and the key files of each host.
    pub fn into_preview(self) -> ImportPreview {
        let mut preview = self.preview;
        preview.forwards = self.forwards.into_iter().map(|(_, spec)| spec).collect();
        preview.identity_files = self.identity_files;
        preview
    }
}
