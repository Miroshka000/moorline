use super::chains::chain_warnings;
use super::forwards::host_forwards;
use super::hop::Hop;
use super::host_record::host_record;
use super::import::SshConfigImport;
use super::key_files::key_files;
use super::route::{Route, route};
use moorline_api::forward::ForwardSpec;
use moorline_api::ids::{ForwardId, HostId};
use moorline_api::model::{Host, ProxySpec};
use moorline_api::store::ImportPreview;
use ssh2_config::{HostParams, HostQuery, SshConfig};
use std::collections::{HashMap, HashSet};

/// The local side of `ssh`: where `%d` points, and whose login `%u` and a missing `User` mean.
pub(super) struct Local {
    pub(super) home: String,
    pub(super) user: String,
}

/// Turns a resolved config into preview hosts, jump hosts before the hosts that use them. Each
/// alias and each inline hop is made once, so loops in the config end instead of recursing.
pub(super) struct Builder<'a> {
    config: &'a SshConfig,
    /// The text `config` was parsed from: directives in one block count in text order.
    text: &'a str,
    local: &'a Local,
    aliases: HashSet<&'a str>,
    /// Alias or inline hop label → the preview host made for it.
    made: HashMap<String, HostId>,
    hosts: Vec<Host>,
    forwards: Vec<(ForwardId, ForwardSpec)>,
    identity_files: Vec<(HostId, Vec<String>)>,
    warnings: Vec<String>,
}

impl<'a> Builder<'a> {
    pub(super) fn new(
        config: &'a SshConfig,
        text: &'a str,
        local: &'a Local,
        aliases: &'a [String],
    ) -> Self {
        Self {
            config,
            text,
            local,
            aliases: aliases.iter().map(String::as_str).collect(),
            made: HashMap::new(),
            hosts: Vec::new(),
            forwards: Vec::new(),
            identity_files: Vec::new(),
            warnings: Vec::new(),
        }
    }

    /// Adds the host of `alias`, and the jump hosts it needs before it.
    pub(super) fn add_alias(&mut self, alias: &str) {
        self.alias_host(alias);
    }

    pub(super) fn finish(self) -> SshConfigImport {
        let mut warnings = self.warnings;
        warnings.extend(chain_warnings(&self.hosts));
        let mut key_files: Vec<String> = Vec::new();
        for file in self.identity_files.iter().flat_map(|(_, files)| files) {
            if !key_files.contains(file) {
                key_files.push(file.clone());
            }
        }
        SshConfigImport {
            preview: ImportPreview {
                hosts: self.hosts,
                key_files,
                warnings,
                ..ImportPreview::default()
            },
            forwards: self.forwards,
            identity_files: self.identity_files,
        }
    }

    fn alias_host(&mut self, alias: &str) -> HostId {
        if let Some(id) = self.made.get(alias) {
            return *id;
        }
        let id = HostId::new();
        self.made.insert(alias.to_owned(), id);
        let params = self.resolve(alias, None);
        let host = self.host(id, alias, alias, &params);
        for spec in host_forwards(id, alias, &params, &mut self.warnings) {
            self.forwards.push((ForwardId::new(), spec));
        }
        self.add(host, alias, &params);
        id
    }

    /// A hop that is a plain alias is that alias' host; any other hop becomes a host of its own,
    /// resolved through the config like `ssh -J` does. Hops carry no forwards (`-J` clears them).
    fn hop_host(&mut self, hop: &Hop) -> HostId {
        if hop.is_plain() && self.aliases.contains(hop.host.as_str()) {
            return self.alias_host(&hop.host);
        }
        let label = hop.label();
        if let Some(id) = self.made.get(&label) {
            return *id;
        }
        let id = HostId::new();
        self.made.insert(label.clone(), id);
        let params = self.resolve(&hop.host, hop.user.as_deref());
        let mut host = self.host(id, &label, &hop.host, &params);
        if let Some(user) = &hop.user {
            host.username.clone_from(user);
        }
        if let Some(port) = hop.port {
            host.port = port;
        }
        self.add(host, &hop.host, &params);
        id
    }

    /// The settings `ssh` uses for `name`; `Match user` sees `user` when the name came with one.
    fn resolve(&self, name: &str, user: Option<&str>) -> HostParams {
        let mut query = HostQuery::new(name);
        if !self.local.user.is_empty() {
            query = query.local_user(self.local.user.as_str());
        }
        if let Some(user) = user {
            query = query.user(user);
        }
        self.config.query_with(&query)
    }

    /// The host `name` resolves to; its jump hosts are made first.
    fn host(&mut self, id: HostId, label: &str, name: &str, params: &HostParams) -> Host {
        let mut host = host_record(id, label, name, params, self.local);
        (host.jump_hosts, host.proxy) = self.reach(label, name, params);
        host
    }

    /// Jump hosts or the proxy command, whichever `ssh` follows for `name`.
    fn reach(
        &mut self,
        label: &str,
        name: &str,
        params: &HostParams,
    ) -> (Vec<HostId>, Option<ProxySpec>) {
        let route = route(self.config, self.text, name, params).unwrap_or_else(|| {
            self.warnings.push(format!(
                "host `{label}`: cannot tell whether ProxyJump or ProxyCommand comes first in the \
                 config (ssh follows the first); ProxyJump is used"
            ));
            Route::Jump(params.proxy_jump.as_deref().unwrap_or_default())
        });
        match route {
            Route::Direct => (Vec::new(), None),
            Route::Jump(hops) => (self.jumps(label, hops), None),
            Route::Command(command) => {
                let command = command.to_owned();
                (Vec::new(), Some(ProxySpec::Command { command }))
            }
        }
    }

    fn jumps(&mut self, label: &str, hops: &[String]) -> Vec<HostId> {
        let mut ids = Vec::new();
        for text in hops {
            match Hop::parse(text) {
                Some(hop) => ids.push(self.hop_host(&hop)),
                None => self.warnings.push(format!(
                    "host `{label}`: ProxyJump hop `{text}` is not [user@]host[:port]"
                )),
            }
        }
        ids
    }

    /// Adds `host` to the preview with its key files.
    fn add(&mut self, host: Host, name: &str, params: &HostParams) {
        let files = key_files(&host, name, params, self.local, &mut self.warnings);
        if !files.is_empty() {
            self.identity_files.push((host.id, files));
        }
        let has_certificate = params.certificate_file.as_ref();
        if has_certificate.is_some_and(|files| !files.is_empty()) {
            self.warnings.push(format!(
                "host `{}`: CertificateFile is not imported: add the certificate to the host's key",
                host.label
            ));
        }
        self.hosts.push(host);
    }
}
