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
        let mut notes = self.forward_notes();
        notes.extend(self.key_file_note());
        let mut preview = self.preview;
        preview.warnings.extend(notes);
        preview
    }

    fn label(&self, id: HostId) -> &str {
        let host = self.preview.hosts.iter().find(|h| h.id == id);
        host.map_or("", |h| h.label.as_str())
    }

    /// One note per host with forwards, in the order the hosts first have one.
    fn forward_notes(&self) -> Vec<String> {
        let mut hosts: Vec<HostId> = Vec::new();
        for (_, forward) in &self.forwards {
            if !hosts.contains(&forward.host) {
                hosts.push(forward.host);
            }
        }
        let list = |host: HostId| -> Vec<String> {
            let of_host = self.forwards.iter().filter(|(_, f)| f.host == host);
            of_host.map(|(_, f)| describe(&f.kind)).collect()
        };
        hosts
            .into_iter()
            .map(|host| {
                format!(
                    "host `{}`: port forwards are not imported yet: {}",
                    self.label(host),
                    list(host).join("; ")
                )
            })
            .collect()
    }

    fn key_file_note(&self) -> Option<String> {
        if self.identity_files.is_empty() {
            return None;
        }
        let pairs: Vec<String> = self
            .identity_files
            .iter()
            .map(|(host, files)| format!("{} → {}", self.label(*host), files.join(", ")))
            .collect();
        Some(format!(
            "key files are not linked to hosts yet: {}",
            pairs.join("; ")
        ))
    }
}
