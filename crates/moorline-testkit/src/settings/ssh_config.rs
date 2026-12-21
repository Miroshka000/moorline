use crate::fixtures::new_host;
use moorline_api::KResult;
use moorline_api::store::{ImportPreview, SshConfigImporter};
use std::path::Path;

/// [`SshConfigImporter`] that answers every path with the same preview (by default
/// [`demo_import_preview`]), so the import wizard works without a real `~/.ssh/config`.
pub struct FakeSshConfigImporter {
    preview: ImportPreview,
}

impl FakeSshConfigImporter {
    pub fn new(preview: ImportPreview) -> Self {
        Self { preview }
    }
}

impl Default for FakeSshConfigImporter {
    fn default() -> Self {
        Self::new(demo_import_preview())
    }
}

impl SshConfigImporter for FakeSshConfigImporter {
    fn preview(&self, _path: &Path) -> KResult<ImportPreview> {
        Ok(self.preview.clone())
    }
}

/// What a typical config yields: a jump host, a host behind it, an inline hop that became its
/// own host, key files and a warning about `Match`.
pub fn demo_import_preview() -> ImportPreview {
    let mut gateway = new_host("gw", "gw.corp.example");
    gateway.username = "ops".to_owned();
    let mut hop = new_host("10.1.0.5", "10.1.0.5");
    hop.username = "ops".to_owned();
    let mut app = new_host("app", "app.internal");
    app.username = "deploy".to_owned();
    app.port = 2200;
    app.jump_hosts = vec![gateway.id, hop.id];
    ImportPreview {
        hosts: vec![gateway, hop, app],
        key_files: vec!["~/.ssh/id_ed25519".to_owned(), "~/.ssh/corp_rsa".to_owned()],
        warnings: vec!["line 14: `Match` blocks are not imported".to_owned()],
        ..ImportPreview::default()
    }
}
