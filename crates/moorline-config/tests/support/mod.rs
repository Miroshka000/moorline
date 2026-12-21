//! Shared setup of the import tests: a home folder holding `.ssh/config`, its import, and a
//! config where the hosts differ in which of ProxyJump and ProxyCommand comes first.
#![allow(dead_code)] // every test binary uses a different part of this module

use moorline_api::model::Host;
use moorline_config::{OpenSshConfigImporter, SshConfigImport};
use std::path::{Path, PathBuf};

/// `ssh` follows whichever of ProxyCommand and ProxyJump it reads first, and `ProxyJump none`
/// stops only later ProxyJumps (OpenSSH `readconf.c`; `ssh -G` 9.5 and 10.3 agree).
pub const PROXY_ORDER: &str = "\
Host legacy
    HostName legacy.example.org
    ProxyCommand nc %h %p
Host jump-first
    ProxyJump bastion
    ProxyCommand nc %h %p
Host command-first
    ProxyCommand nc %h %p
    ProxyJump bastion
Host direct
    ProxyCommand none
Host bastion
    HostName bastion.example.net
    ProxyJump none
Host none-first
    ProxyJump none
    ProxyCommand nc %h %p
Host *
    ProxyJump bastion
";

/// `ssh` on Windows takes `/` in paths, also in its config files.
pub fn forward_slashes(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// A home folder with `config` as `.ssh/config` and `files` next to it; the config's path.
pub fn home_with(config: &str, files: &[(&str, &[u8])]) -> (tempfile::TempDir, PathBuf) {
    let home = tempfile::tempdir().unwrap();
    let ssh_dir = home.path().join(".ssh");
    for (name, bytes) in files {
        let file = ssh_dir.join(name);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, bytes).unwrap();
    }
    std::fs::create_dir_all(&ssh_dir).unwrap();
    let path = ssh_dir.join("config");
    std::fs::write(&path, config).unwrap();
    (home, path)
}

/// The import of `path`, resolved against `home` and the local login `user`.
pub fn import(home: &Path, path: &Path, user: &str) -> SshConfigImport {
    let importer = OpenSshConfigImporter::new()
        .with_home_dir(home)
        .with_local_user(user);
    importer.import(path).unwrap()
}

/// The preview host labelled `label`.
pub fn host<'i>(imported: &'i SshConfigImport, label: &str) -> &'i Host {
    let hosts = &imported.preview.hosts;
    hosts.iter().find(|h| h.label == label).unwrap_or_else(|| {
        let labels: Vec<&str> = hosts.iter().map(|h| h.label.as_str()).collect();
        panic!("no host `{label}` in {labels:?}")
    })
}
