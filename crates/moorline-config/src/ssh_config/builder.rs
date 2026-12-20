use super::chains::chain_warnings;
use super::forwards::host_forwards;
use super::hop::Hop;
use super::import::SshConfigImport;
use super::tokens::{Tokens, expand, expand_host_name};
use chrono::Utc;
use moorline_api::agent::AgentMode;
use moorline_api::forward::ForwardSpec;
use moorline_api::ids::{ForwardId, HostId};
use moorline_api::model::{Host, HostAppearance, ProxySpec};
use moorline_api::store::ImportPreview;
use ssh2_config::{ForwardAgent, HostParams, HostQuery, SshConfig};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;

/// Port when the config names none.
const DEFAULT_PORT: u16 = 22;

/// The local side of `ssh`: where `%d` points, and whose login `%u` and a missing `User` mean.
pub(super) struct Local {
    pub(super) home: String,
    pub(super) user: String,
}

/// Turns a resolved config into preview hosts, jump hosts before the hosts that use them. Each
/// alias and each inline hop is made once, so loops in the config end instead of recursing.
pub(super) struct Builder<'a> {
    config: &'a SshConfig,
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
    pub(super) fn new(config: &'a SshConfig, local: &'a Local, aliases: &'a [String]) -> Self {
        Self {
            config,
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
        let jump_hosts = self.jumps(label, params);
        let proxy = self.proxy(label, params, !jump_hosts.is_empty());
        let address = params
            .host_name
            .as_deref()
            .map_or_else(|| name.to_owned(), |h| expand_host_name(h, name));
        let forward_agent = &params.forward_agent;
        let now = Utc::now();
        Host {
            id,
            label: label.to_owned(),
            address,
            port: params.port.unwrap_or(DEFAULT_PORT),
            username: params
                .user
                .clone()
                .unwrap_or_else(|| self.local.user.clone()),
            group: None,
            tags: Vec::new(),
            identity: None,
            jump_hosts,
            proxy,
            agent_forwarding: matches!(
                forward_agent,
                Some(ForwardAgent::Yes | ForwardAgent::Socket(_))
            ),
            keepalive_secs: keepalive_secs(params),
            env: env(params),
            startup_command: None,
            pinned_snippets: Vec::new(),
            agent_mode: AgentMode::default(),
            appearance: HostAppearance::default(),
            notes: String::new(),
            created_at: now,
            updated_at: now,
        }
    }

    fn jumps(&mut self, label: &str, params: &HostParams) -> Vec<HostId> {
        let Some(hops) = params.proxy_jump.as_deref() else {
            return Vec::new();
        };
        if matches!(hops, [only] if only.eq_ignore_ascii_case("none")) {
            return Vec::new();
        }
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

    fn proxy(&mut self, label: &str, params: &HostParams, has_jumps: bool) -> Option<ProxySpec> {
        let command = params
            .proxy_command
            .as_deref()
            .filter(|c| !c.eq_ignore_ascii_case("none"))?;
        if has_jumps {
            self.warnings.push(format!(
                "host `{label}`: both ProxyJump and ProxyCommand are set; ProxyJump is used"
            ));
            return None;
        }
        Some(ProxySpec::Command {
            command: command.to_owned(),
        })
    }

    /// Adds `host` to the preview with its key files.
    fn add(&mut self, host: Host, name: &str, params: &HostParams) {
        let files = self.key_files(&host, name, params);
        if !files.is_empty() {
            self.identity_files.push((host.id, files));
        }
        if params
            .certificate_file
            .as_ref()
            .is_some_and(|files| !files.is_empty())
        {
            self.warnings.push(format!(
                "host `{}`: CertificateFile is not imported: add the certificate to the host's key",
                host.label
            ));
        }
        self.hosts.push(host);
    }

    fn key_files(&mut self, host: &Host, name: &str, params: &HostParams) -> Vec<String> {
        let tokens = Tokens {
            home: &self.local.home,
            host: &host.address,
            alias: name,
            port: host.port,
            remote_user: &host.username,
            local_user: &self.local.user,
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
                Err(token) => self.warnings.push(format!(
                    "host `{}`: IdentityFile `{raw}` uses %{token}, which is not expanded",
                    host.label
                )),
            }
        }
        files
    }
}

fn keepalive_secs(params: &HostParams) -> Option<u32> {
    params
        .server_alive_interval
        .map(|interval| interval.as_secs())
        .filter(|secs| *secs > 0)
        .and_then(|secs| u32::try_from(secs).ok())
}

fn env(params: &HostParams) -> BTreeMap<String, String> {
    params
        .set_env
        .as_ref()
        .map(|set_env| set_env.0.iter().cloned().collect())
        .unwrap_or_default()
}
