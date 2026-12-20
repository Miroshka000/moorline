use super::glob::has_wildcards;
use super::{glob_escape, glob_match, is_simple_command, normalize_command};
use crate::agent::{HostFacts, ToolName};
use crate::ids::{GroupId, HostId};
use crate::{KError, KResult};
use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RuleAction {
    Allow,
    Ask,
    Deny,
}

/// Which parts of a call a rule applies to.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum RuleScope {
    /// Every host and this machine.
    #[default]
    All,
    /// Files on this machine only.
    Local,
    Host(HostId),
    /// Hosts in this group or any of its subgroups.
    Group(GroupId),
    Tag(String),
}

/// What a rule is matched against: a remote host or this machine.
#[derive(Debug, Clone, Copy)]
pub enum RuleTarget<'a> {
    Host(&'a HostFacts),
    Local,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PermissionRule {
    pub tool: ToolName,
    /// `None` covers the whole tool.
    #[serde(default)]
    pub pattern: Option<String>,
    pub action: RuleAction,
    #[serde(default)]
    pub scope: RuleScope,
    /// Only calls from this MCP client (temporary grants are bound to the client that asked).
    #[serde(default)]
    pub client: Option<String>,
    /// A temporary grant stops matching at this moment.
    #[serde(default)]
    pub expires_at: Option<DateTime<Utc>>,
}

impl PermissionRule {
    /// Parse `tool` or `tool(pattern)` as typed in the rules editor.
    pub fn parse(text: &str, action: RuleAction, scope: RuleScope) -> KResult<Self> {
        let text = text.trim();
        let (tool, pattern) = match text.split_once('(') {
            None => (text, None),
            Some((tool, rest)) => {
                let pattern = rest
                    .strip_suffix(')')
                    .ok_or_else(|| KError::Invalid(format!("rule `{text}`: missing `)`")))?;
                if pattern.is_empty() {
                    return Err(KError::Invalid(format!(
                        "rule `{text}`: empty pattern, write `{}` for the whole tool",
                        tool.trim()
                    )));
                }
                (tool.trim(), Some(pattern.to_owned()))
            }
        };
        Ok(Self {
            tool: tool.parse()?,
            pattern,
            action,
            scope,
            client: None,
            expires_at: None,
        })
    }

    /// An allow rule for exactly this subject: what "allow for 10 minutes" and "always" save.
    pub fn exact_grant(
        tool: ToolName,
        scope: RuleScope,
        subject: &str,
        client: Option<String>,
        expires_at: Option<DateTime<Utc>>,
    ) -> Self {
        Self {
            tool,
            pattern: Some(glob_escape(&normalize_subject(tool, subject))),
            action: RuleAction::Allow,
            scope,
            client,
            expires_at,
        }
    }

    /// Does the rule apply to this call part at all (tool, client, expiry, scope)?
    pub fn applies(
        &self,
        tool: ToolName,
        client: &str,
        target: RuleTarget<'_>,
        now: DateTime<Utc>,
    ) -> bool {
        self.tool == tool
            && self.expires_at.is_none_or(|end| now < end)
            && self.client.as_deref().is_none_or(|c| c == client)
            && self.scope_covers(target)
    }

    /// Does the pattern match the subject, under the restrictions in the module docs?
    pub fn matches_subject(&self, target: RuleTarget<'_>, subject: &str) -> bool {
        let Some(pattern) = &self.pattern else {
            return true;
        };
        if self.action == RuleAction::Allow {
            let unsafe_subject = if self.tool == ToolName::Exec {
                has_wildcards(pattern) && !is_simple_command(subject)
            } else {
                has_parent_segment(subject)
            };
            return !unsafe_subject && glob_match(pattern, &normalize_subject(self.tool, subject));
        }
        let subject = normalize_subject(self.tool, subject);
        match target {
            RuleTarget::Local => glob_match(&pattern.to_lowercase(), &subject.to_lowercase()),
            RuleTarget::Host(_) => glob_match(pattern, &subject),
        }
    }

    fn scope_covers(&self, target: RuleTarget<'_>) -> bool {
        match (&self.scope, target) {
            (RuleScope::All, _) | (RuleScope::Local, RuleTarget::Local) => true,
            (RuleScope::Host(id), RuleTarget::Host(host)) => *id == host.id,
            (RuleScope::Group(group), RuleTarget::Host(host)) => host.groups.contains(group),
            (RuleScope::Tag(tag), RuleTarget::Host(host)) => host.tags.contains(tag),
            _ => false,
        }
    }
}

/// Shows the rule as typed in the editor: `tool` or `tool(pattern)`.
impl fmt::Display for PermissionRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.pattern {
            Some(pattern) => write!(f, "{}({pattern})", self.tool),
            None => write!(f, "{}", self.tool),
        }
    }
}

fn normalize_subject(tool: ToolName, subject: &str) -> Cow<'_, str> {
    if tool == ToolName::Exec {
        Cow::Owned(normalize_command(subject))
    } else {
        Cow::Borrowed(subject)
    }
}

fn has_parent_segment(path: &str) -> bool {
    path.split(['/', '\\']).any(|segment| segment == "..")
}
