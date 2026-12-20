use super::forwards::describe;
use moorline_api::forward::ForwardSpec;
use moorline_api::ids::{ForwardId, HostId};
use moorline_api::store::ImportPreview;

/// Everything a config yields, including what `ImportPreview` has no place for yet
/// (`docs/interface-requests/P4.md`): the saved forwards and the key files of each host.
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
    /// The preview alone. What it cannot carry is named in its warnings, so the user can set it
    /// up by hand: the forwards of each host and which host uses which key file.
    pub fn into_preview(self) -> ImportPreview {
        let mut preview = self.preview;
        let label = |id: HostId| {
            preview
                .hosts
                .iter()
                .find(|h| h.id == id)
                .map_or_else(String::new, |h| h.label.clone())
        };
        let mut notes = Vec::new();
        let mut hosts_with_forwards: Vec<HostId> = Vec::new();
        for (_, forward) in &self.forwards {
            if !hosts_with_forwards.contains(&forward.host) {
                hosts_with_forwards.push(forward.host);
            }
        }
        for host in hosts_with_forwards {
            let list: Vec<String> = self
                .forwards
                .iter()
                .filter(|(_, f)| f.host == host)
                .map(|(_, f)| describe(&f.kind))
                .collect();
            notes.push(format!(
                "host `{}`: port forwards are not imported yet: {}",
                label(host),
                list.join("; ")
            ));
        }
        if !self.identity_files.is_empty() {
            let pairs: Vec<String> = self
                .identity_files
                .iter()
                .map(|(host, files)| format!("{} → {}", label(*host), files.join(", ")))
                .collect();
            notes.push(format!(
                "key files are not linked to hosts yet: {}",
                pairs.join("; ")
            ));
        }
        preview.warnings.extend(notes);
        preview
    }
}
