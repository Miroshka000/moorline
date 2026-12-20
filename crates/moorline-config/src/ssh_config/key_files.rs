use super::builder::Local;
use super::tokens::{Tokens, expand};
use moorline_api::model::Host;
use ssh2_config::HostParams;
use std::path::PathBuf;

/// The `IdentityFile` paths of `host` (resolved from `name`), tokens expanded, in the order `ssh`
/// tries them. A path with a token that is not expanded is left out with a warning.
pub(super) fn key_files(
    host: &Host,
    name: &str,
    params: &HostParams,
    local: &Local,
    warnings: &mut Vec<String>,
) -> Vec<String> {
    let tokens = Tokens {
        home: &local.home,
        host: &host.address,
        alias: name,
        port: host.port,
        remote_user: &host.username,
        local_user: &local.user,
    };
    let mut files = Vec::new();
    for path in params.identity_file.iter().flatten() {
        // `~/.ssh/id` comes back as `C:\Users\me\.ssh/id` on Windows: one kind of separator.
        let path: PathBuf = path.components().collect();
        let raw = path.to_string_lossy();
        if raw.eq_ignore_ascii_case("none") {
            continue;
        }
        match expand(&raw, &tokens) {
            Ok(file) if !files.contains(&file) => files.push(file),
            Ok(_) => {}
            Err(token) => warnings.push(format!(
                "host `{}`: IdentityFile `{raw}` uses %{token}, which is not expanded",
                host.label
            )),
        }
    }
    files
}
