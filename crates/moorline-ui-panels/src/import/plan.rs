//! Choosing what to take from an `~/.ssh/config` preview.

use moorline_api::ids::HostId;
use moorline_api::model::{Host, Identity, IdentityKind};
use moorline_api::store::ImportPreview;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The wizard's choices over one preview.
#[derive(Debug, Clone)]
pub struct ImportChoice {
    pub preview: ImportPreview,
    /// Indices into `preview.hosts`.
    pub hosts: BTreeSet<usize>,
    /// Indices into `preview.key_files`.
    pub key_files: BTreeSet<usize>,
    /// Hosts already in the vault (same address, port and user), unchecked at first: preview
    /// index → the saved host.
    pub duplicates: BTreeMap<usize, HostId>,
}

impl ImportChoice {
    /// Everything new is checked; hosts and key files already saved are not (key paths are
    /// compared with `~` expanded to `home`).
    pub fn new(
        preview: ImportPreview,
        saved_hosts: &[Host],
        identities: &[Identity],
        home: Option<&Path>,
    ) -> Self {
        let duplicates: BTreeMap<usize, HostId> = (preview.hosts.iter().enumerate())
            .filter_map(|(index, host)| {
                let saved = saved_hosts
                    .iter()
                    .find(|saved| same_endpoint(saved, host))?;
                Some((index, saved.id))
            })
            .collect();
        let hosts = (0..preview.hosts.len())
            .filter(|index| !duplicates.contains_key(index))
            .collect();
        let key_files = preview
            .key_files
            .iter()
            .enumerate()
            .filter(|(_, path)| {
                let path = expand_home(path, home);
                !identities
                    .iter()
                    .any(|identity| is_key_file(identity, &path))
            })
            .map(|(index, _)| index)
            .collect();
        Self {
            preview,
            hosts,
            key_files,
            duplicates,
        }
    }

    /// Picks or drops the host at `index` of the preview.
    pub fn toggle_host(&mut self, index: usize) {
        if !self.hosts.remove(&index) {
            self.hosts.insert(index);
        }
    }

    /// Picks or drops the key file at `index` of the preview.
    pub fn toggle_key_file(&mut self, index: usize) {
        if !self.key_files.remove(&index) {
            self.key_files.insert(index);
        }
    }

    /// The checked hosts plus the jump hosts they need from the preview, in preview order.
    /// A jump through a host that is already saved (and not checked again) uses the saved one.
    /// The second list names the hosts added only because something jumps through them.
    pub fn hosts_to_save(&self) -> (Vec<Host>, Vec<String>) {
        let mut wanted: BTreeSet<usize> = self.hosts.clone();
        let mut queue: Vec<usize> = wanted.iter().copied().collect();
        while let Some(index) = queue.pop() {
            for jump in &self.preview.hosts[index].jump_hosts {
                if let Some(dep) = self.index_of(*jump)
                    && self.saved_instead(dep).is_none()
                    && wanted.insert(dep)
                {
                    queue.push(dep);
                }
            }
        }
        let added = wanted
            .difference(&self.hosts)
            .map(|index| self.preview.hosts[*index].label.clone())
            .collect();
        let hosts = wanted
            .iter()
            .map(|index| self.with_saved_jumps(&self.preview.hosts[*index]))
            .collect();
        (hosts, added)
    }

    /// The saved host that stands for preview host `index` when it is not imported again.
    fn saved_instead(&self, index: usize) -> Option<HostId> {
        (!self.hosts.contains(&index))
            .then(|| self.duplicates.get(&index).copied())
            .flatten()
    }

    fn with_saved_jumps(&self, host: &Host) -> Host {
        let mut host = host.clone();
        for jump in &mut host.jump_hosts {
            if let Some(saved) = self.index_of(*jump).and_then(|dep| self.saved_instead(dep)) {
                *jump = saved;
            }
        }
        host
    }

    /// Paths of the picked key files.
    pub fn key_files_to_add(&self) -> Vec<String> {
        self.key_files
            .iter()
            .map(|index| self.preview.key_files[*index].clone())
            .collect()
    }

    fn index_of(&self, id: HostId) -> Option<usize> {
        self.preview.hosts.iter().position(|host| host.id == id)
    }
}

fn same_endpoint(a: &Host, b: &Host) -> bool {
    a.address.eq_ignore_ascii_case(&b.address) && a.port == b.port && a.username == b.username
}

fn is_key_file(identity: &Identity, path: &str) -> bool {
    matches!(&identity.kind, IdentityKind::KeyFile { path: saved, .. } if saved == path)
}

/// `~/x` → `<home>/x`, so key file identities hold paths the SSH layer can open.
pub fn expand_home(path: &str, home: Option<&Path>) -> String {
    match (path.strip_prefix("~/").or(path.strip_prefix("~\\")), home) {
        (Some(rest), Some(home)) => home.join(rest).to_string_lossy().into_owned(),
        _ => path.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_testkit::demo_import_preview;
    use moorline_testkit::fixtures::new_host;

    #[test]
    fn new_hosts_and_keys_start_checked() {
        let preview = demo_import_preview();
        let choice = ImportChoice::new(preview.clone(), &[], &[], None);
        assert_eq!(choice.hosts.len(), preview.hosts.len());
        assert_eq!(choice.key_files_to_add(), preview.key_files);
    }

    #[test]
    fn hosts_already_saved_start_unchecked() {
        let preview = demo_import_preview();
        let mut saved = new_host("gateway", "GW.corp.example");
        saved.username = "ops".into();
        let saved_id = saved.id;
        let choice = ImportChoice::new(preview, &[saved], &[], None);
        assert_eq!(choice.duplicates, BTreeMap::from([(0, saved_id)]));
        assert!(!choice.hosts.contains(&0));
        // `app` jumps through the gateway: it uses the saved one instead of a second copy.
        let (hosts, added) = choice.hosts_to_save();
        let labels: Vec<&str> = hosts.iter().map(|h| h.label.as_str()).collect();
        assert_eq!(labels, ["10.1.0.5", "app"]);
        assert!(added.is_empty());
        assert_eq!(hosts[1].jump_hosts[0], saved_id);
    }

    #[test]
    fn jump_hosts_come_along_with_the_host_behind_them() {
        let preview = demo_import_preview();
        let mut choice = ImportChoice::new(preview, &[], &[], None);
        choice.toggle_host(0);
        choice.toggle_host(1);
        let (hosts, added) = choice.hosts_to_save();
        let labels: Vec<&str> = hosts.iter().map(|h| h.label.as_str()).collect();
        assert_eq!(labels, ["gw", "10.1.0.5", "app"]);
        assert_eq!(added, ["gw", "10.1.0.5"]);
    }

    #[test]
    fn home_is_expanded_in_key_paths() {
        let home = Path::new("/home/me");
        assert_eq!(
            expand_home("~/.ssh/id_ed25519", Some(home)),
            home.join(".ssh/id_ed25519").to_string_lossy()
        );
        assert_eq!(expand_home("/etc/key", Some(home)), "/etc/key");
    }
}
