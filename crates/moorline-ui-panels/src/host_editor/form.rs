//! The host editor's fields as typed, and turning them back into a `Host`.

use super::jumps::{self, JumpProblem};
use super::proxy::{ProxyForm, ProxyProblem};
use chrono::{DateTime, Utc};
use moorline_api::agent::AgentMode;
use moorline_api::ids::{GroupId, HostId, IdentityId};
use moorline_api::model::Host;
use moorline_api::shell::EnvName;
use std::collections::BTreeMap;

pub const DEFAULT_SSH_PORT: u16 = 22;

/// A field the user has to fix, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostProblem {
    AddressMissing,
    AddressHasSpaces,
    Port,
    UserMissing,
    Keepalive,
    /// Line number (from 1) of an env line that is not `NAME=value` with a valid name.
    EnvLine(usize),
    Color,
    Jump(JumpProblem),
    Proxy(ProxyProblem),
}

/// Everything the editor shows, as the user typed it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct HostForm {
    pub label: String,
    pub address: String,
    pub port: String,
    pub username: String,
    pub group: Option<GroupId>,
    pub tags: String,
    pub identity: Option<IdentityId>,
    pub jump_hosts: Vec<HostId>,
    pub proxy: ProxyForm,
    pub agent_forwarding: bool,
    pub keepalive: String,
    /// One `NAME=value` per line.
    pub env: String,
    pub startup_command: String,
    pub agent_mode: AgentMode,
    pub color: String,
    pub notes: String,
}

impl HostForm {
    pub fn from_host(host: &Host) -> Self {
        Self {
            label: host.label.clone(),
            address: host.address.clone(),
            port: host.port.to_string(),
            username: host.username.clone(),
            group: host.group,
            tags: host.tags.join(", "),
            identity: host.identity,
            jump_hosts: host.jump_hosts.clone(),
            proxy: ProxyForm::from_spec(host.proxy.as_ref()),
            agent_forwarding: host.agent_forwarding,
            keepalive: host
                .keepalive_secs
                .map(|s| s.to_string())
                .unwrap_or_default(),
            env: host
                .env
                .iter()
                .map(|(name, value)| format!("{name}={value}"))
                .collect::<Vec<_>>()
                .join("\n"),
            startup_command: host.startup_command.clone().unwrap_or_default(),
            agent_mode: host.agent_mode,
            color: host.appearance.color.clone().unwrap_or_default(),
            notes: host.notes.clone(),
        }
    }

    /// `base` with the form's values, or every problem. `others` are the saved hosts, for the
    /// jump chain check; `now` becomes `updated_at`.
    pub fn apply(
        &self,
        mut base: Host,
        others: &[Host],
        now: DateTime<Utc>,
    ) -> Result<Host, Vec<HostProblem>> {
        let mut problems = Vec::new();
        let address = self.address.trim();
        if address.is_empty() {
            problems.push(HostProblem::AddressMissing);
        } else if address.contains(char::is_whitespace) {
            problems.push(HostProblem::AddressHasSpaces);
        }
        let port = parse_port(&self.port).unwrap_or_else(|| {
            problems.push(HostProblem::Port);
            DEFAULT_SSH_PORT
        });
        let username = self.username.trim();
        if username.is_empty() {
            problems.push(HostProblem::UserMissing);
        }
        let keepalive = parse_keepalive(&self.keepalive).unwrap_or_else(|| {
            problems.push(HostProblem::Keepalive);
            None
        });
        let env = parse_env(&self.env).unwrap_or_else(|line| {
            problems.push(HostProblem::EnvLine(line));
            BTreeMap::new()
        });
        let color = parse_color(&self.color).unwrap_or_else(|| {
            problems.push(HostProblem::Color);
            None
        });
        if let Err(problem) = jumps::expand(base.id, &self.jump_hosts, others) {
            problems.push(HostProblem::Jump(problem));
        }
        let proxy = self.proxy.to_spec().unwrap_or_else(|problem| {
            problems.push(HostProblem::Proxy(problem));
            None
        });
        if !problems.is_empty() {
            return Err(problems);
        }
        let label = self.label.trim();
        base.label = if label.is_empty() { address } else { label }.to_owned();
        base.address = address.to_owned();
        base.port = port;
        base.username = username.to_owned();
        base.group = self.group;
        base.tags = parse_tags(&self.tags);
        base.identity = self.identity;
        base.jump_hosts = self.jump_hosts.clone();
        base.proxy = proxy;
        base.agent_forwarding = self.agent_forwarding;
        base.keepalive_secs = keepalive;
        base.env = env;
        base.startup_command = non_empty(&self.startup_command);
        base.agent_mode = self.agent_mode;
        base.appearance.color = color;
        base.notes = self.notes.trim_end().to_owned();
        base.updated_at = now;
        Ok(base)
    }
}

/// 1..=65535; empty means 22.
pub fn parse_port(text: &str) -> Option<u16> {
    let text = text.trim();
    if text.is_empty() {
        return Some(DEFAULT_SSH_PORT);
    }
    text.parse().ok().filter(|port| *port != 0)
}

/// Seconds; empty or 0 means "no keepalive". `None` = not a number.
fn parse_keepalive(text: &str) -> Option<Option<u32>> {
    let text = text.trim();
    if text.is_empty() {
        return Some(None);
    }
    text.parse::<u32>()
        .ok()
        .map(|secs| (secs > 0).then_some(secs))
}

/// `NAME=value` lines; blank lines are skipped. `Err(line)` names the first bad one.
fn parse_env(text: &str) -> Result<BTreeMap<String, String>, usize> {
    let mut env = BTreeMap::new();
    for (index, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let (name, value) = line.split_once('=').ok_or(index + 1)?;
        let name = EnvName::new(name.trim()).map_err(|_| index + 1)?;
        env.insert(name.as_str().to_owned(), value.to_owned());
    }
    Ok(env)
}

/// `#rrggbb` or empty.
fn parse_color(text: &str) -> Option<Option<String>> {
    let text = text.trim();
    if text.is_empty() {
        return Some(None);
    }
    let hex = text.strip_prefix('#')?;
    (hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()))
        .then(|| Some(text.to_ascii_lowercase()))
}

/// Comma- or space-separated, trimmed, without duplicates, in order.
fn parse_tags(text: &str) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    for tag in text
        .split([',', ' '])
        .map(str::trim)
        .filter(|t| !t.is_empty())
    {
        if !tags.iter().any(|known| known == tag) {
            tags.push(tag.to_owned());
        }
    }
    tags
}

fn non_empty(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

#[cfg(test)]
mod tests;
