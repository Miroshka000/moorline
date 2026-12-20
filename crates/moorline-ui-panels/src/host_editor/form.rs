//! The host editor's fields as typed, and turning them back into a `Host`.

use super::jumps::{self, JumpProblem};
use super::proxy::{ProxyForm, ProxyProblem};
use chrono::{DateTime, Utc};
use moorline_api::agent::AgentMode;
use moorline_api::ids::{GroupId, HostId, IdentityId};
use moorline_api::model::{Host, ProxySpec};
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
        let checked = self.check(base.id, others)?;
        let address = self.address.trim();
        let label = self.label.trim();
        base.label = if label.is_empty() { address } else { label }.to_owned();
        base.address = address.to_owned();
        base.port = checked.port;
        base.username = self.username.trim().to_owned();
        base.group = self.group;
        base.tags = parse_tags(&self.tags);
        base.identity = self.identity;
        base.jump_hosts = self.jump_hosts.clone();
        base.proxy = checked.proxy;
        base.agent_forwarding = self.agent_forwarding;
        base.keepalive_secs = checked.keepalive;
        base.env = checked.env;
        base.startup_command = non_empty(&self.startup_command);
        base.agent_mode = self.agent_mode;
        base.appearance.color = checked.color;
        base.notes = self.notes.trim_end().to_owned();
        base.updated_at = now;
        Ok(base)
    }

    /// Parses the fields that can be wrong; collects every problem.
    fn check(&self, host: HostId, others: &[Host]) -> Result<Checked, Vec<HostProblem>> {
        let mut problems = Vec::new();
        let address = self.address.trim();
        if address.is_empty() {
            problems.push(HostProblem::AddressMissing);
        } else if address.contains(char::is_whitespace) {
            problems.push(HostProblem::AddressHasSpaces);
        }
        let port = noted(parse_port(&self.port), HostProblem::Port, &mut problems);
        if self.username.trim().is_empty() {
            problems.push(HostProblem::UserMissing);
        }
        let keepalive = noted(
            parse_keepalive(&self.keepalive),
            HostProblem::Keepalive,
            &mut problems,
        );
        let env = (parse_env(&self.env))
            .map_err(|line| problems.push(HostProblem::EnvLine(line)))
            .ok();
        let color = noted(parse_color(&self.color), HostProblem::Color, &mut problems);
        if let Err(problem) = jumps::expand(host, &self.jump_hosts, others) {
            problems.push(HostProblem::Jump(problem));
        }
        let proxy = self
            .proxy
            .to_spec()
            .map_err(|p| problems.push(HostProblem::Proxy(p)))
            .ok();
        match (port, keepalive, env, color, proxy) {
            (Some(port), Some(keepalive), Some(env), Some(color), Some(proxy))
                if problems.is_empty() =>
            {
                Ok(Checked {
                    port,
                    keepalive,
                    env,
                    color,
                    proxy,
                })
            }
            _ => Err(problems),
        }
    }
}

/// The fields of a form that passed every check.
struct Checked {
    port: u16,
    keepalive: Option<u32>,
    env: BTreeMap<String, String>,
    color: Option<String>,
    proxy: Option<ProxySpec>,
}

/// `value`, recording `problem` when there is none.
fn noted<T>(value: Option<T>, problem: HostProblem, problems: &mut Vec<HostProblem>) -> Option<T> {
    if value.is_none() {
        problems.push(problem);
    }
    value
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
