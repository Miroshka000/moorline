//! Permission rules in Claude Code's style: `tool` or `tool(pattern)`, e.g.
//! `exec(systemctl status *)`, `fs_write(/etc/nginx/*)`, `transfer(C:/Users/me/share/*)`.
//!
//! A pattern is a glob over the call's subject (see [`super::CallPart`]): `*` matches any run
//! of characters including `/` and spaces, `?` one character, `\` makes the next one literal.
//! `exec` subjects are compared with runs of spaces and tabs collapsed ([`normalize_command`]).
//! - An allow pattern with wildcards on `exec` matches only simple commands (see
//!   [`is_simple_command`]), so `exec(ls *)` never allows `ls; rm -rf ~`. A pattern without
//!   wildcards (an exact grant) matches that one command text. A rule without a pattern covers
//!   the whole tool.
//! - An allow pattern never matches a path subject that still has a `..` segment.
//! - Deny and ask patterns on `exec` are a convenience, not a boundary: a command can always be
//!   rephrased. Bound free-form commands with modes instead.
//! - On local paths deny and ask patterns ignore case; allow patterns match exactly.

use super::policy::HostFacts;
use super::service::ToolName;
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

/// Characters that let a shell chain, substitute, redirect, expand or escape. A command with
/// any of them (or a control character such as a newline) is not simple.
const SHELL_METACHARACTERS: &[char] = &[
    ';', '&', '|', '$', '`', '<', '>', '(', ')', '\\', '\'', '"', '{', '}', '[', ']', '*', '?',
    '!', '^',
];

/// True when `command` is one plain command: no shell metacharacters, no control characters.
pub fn is_simple_command(command: &str) -> bool {
    !command.trim().is_empty()
        && !command
            .chars()
            .any(|c| c.is_control() || SHELL_METACHARACTERS.contains(&c))
}

/// Trims and collapses runs of spaces and tabs to one space, for matching commands. Newlines
/// stay: `a\nb` is two commands and must never compare equal to `a b`.
pub fn normalize_command(command: &str) -> String {
    let mut normalized = String::with_capacity(command.len());
    let mut pending_space = false;
    for c in command.trim_matches([' ', '\t']).chars() {
        if c == ' ' || c == '\t' {
            pending_space = true;
            continue;
        }
        if pending_space {
            normalized.push(' ');
            pending_space = false;
        }
        normalized.push(c);
    }
    normalized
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GlobToken {
    AnyRun,
    AnyOne,
    Literal(char),
}

fn glob_tokens(pattern: &str) -> Vec<GlobToken> {
    let mut tokens = Vec::with_capacity(pattern.len());
    let mut chars = pattern.chars();
    while let Some(c) = chars.next() {
        tokens.push(match c {
            '*' => GlobToken::AnyRun,
            '?' => GlobToken::AnyOne,
            '\\' => GlobToken::Literal(chars.next().unwrap_or('\\')),
            other => GlobToken::Literal(other),
        });
    }
    tokens
}

fn has_wildcards(pattern: &str) -> bool {
    glob_tokens(pattern)
        .iter()
        .any(|t| matches!(t, GlobToken::AnyRun | GlobToken::AnyOne))
}

/// Glob match of the whole `text`: `*` any run (also empty), `?` one character, `\x` literal `x`.
pub fn glob_match(pattern: &str, text: &str) -> bool {
    let tokens = glob_tokens(pattern);
    let text: Vec<char> = text.chars().collect();
    let (mut ti, mut xi) = (0, 0);
    // Last `*` seen: (its token index, the text index it currently stops at).
    let mut backtrack: Option<(usize, usize)> = None;
    while xi < text.len() {
        match tokens.get(ti) {
            Some(GlobToken::AnyRun) => {
                backtrack = Some((ti, xi));
                ti += 1;
            }
            Some(GlobToken::AnyOne) => {
                ti += 1;
                xi += 1;
            }
            Some(GlobToken::Literal(c)) if *c == text[xi] => {
                ti += 1;
                xi += 1;
            }
            _ => match backtrack {
                Some((star, stop)) => {
                    ti = star + 1;
                    xi = stop + 1;
                    backtrack = Some((star, stop + 1));
                }
                None => return false,
            },
        }
    }
    tokens[ti..].iter().all(|t| *t == GlobToken::AnyRun)
}

/// Escapes `*`, `?` and `\` so the glob matches `text` literally.
pub fn glob_escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '*' | '?' | '\\') {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::AgentMode;

    fn host() -> HostFacts {
        HostFacts {
            id: HostId::new(),
            mode: AgentMode::Ask,
            groups: vec![],
            tags: vec!["prod".into()],
        }
    }

    fn rule(text: &str, action: RuleAction) -> PermissionRule {
        PermissionRule::parse(text, action, RuleScope::All).unwrap()
    }

    #[test]
    fn glob_star_question_and_escapes() {
        assert!(glob_match(
            "systemctl status *",
            "systemctl status nginx.service"
        ));
        assert!(glob_match("*", ""));
        assert!(glob_match("a*b*c", "aXbYbZc"));
        assert!(!glob_match("a*b*c", "aXbYbZ"));
        assert!(glob_match("/etc/nginx/*", "/etc/nginx/sites/a.conf"));
        assert!(glob_match("h?st", "host"));
        assert!(!glob_match("h?st", "hst"));
        assert!(glob_match(r"a\*b", "a*b"));
        assert!(!glob_match(r"a\*b", "aXb"));
        assert!(glob_match("путь/*", "путь/файл"));
        assert!(!glob_match("uptime", "uptime -p"));
    }

    #[test]
    fn escape_round_trips_through_match() {
        for text in ["plain", "a*b", "what?", r"C:\Users\x", "*?\\"] {
            assert!(glob_match(&glob_escape(text), text), "{text}");
        }
        assert!(!glob_match(&glob_escape("a*b"), "aXb"));
    }

    #[test]
    fn simple_command_rejects_shell_syntax() {
        assert!(is_simple_command("systemctl status nginx"));
        assert!(is_simple_command("df -h ~"));
        for cmd in [
            "ls; rm -rf ~",
            "ls && rm -rf ~",
            "ls | sh",
            "echo $(id)",
            "echo `id`",
            "cat < /etc/shadow",
            "echo x > /etc/passwd",
            "ls\nrm -rf ~",
            "ls\rrm",
            "rm -rf {a,b}",
            "rm *",
            "echo 'x'",
            r"ls \; rm",
            "",
            "   ",
        ] {
            assert!(!is_simple_command(cmd), "{cmd:?}");
        }
    }

    #[test]
    fn exec_allow_pattern_needs_a_simple_command() {
        let allow = rule("exec(systemctl status *)", RuleAction::Allow);
        let h = host();
        assert!(allow.matches_subject(RuleTarget::Host(&h), "systemctl  status   nginx"));
        assert!(!allow.matches_subject(RuleTarget::Host(&h), "systemctl status x; rm -rf ~"));
        assert!(!allow.matches_subject(RuleTarget::Host(&h), "systemctl status x\nrm -rf ~"));
        let whole_tool = rule("exec", RuleAction::Allow);
        assert!(whole_tool.matches_subject(RuleTarget::Host(&h), "ls; rm -rf ~"));
    }

    #[test]
    fn exec_deny_pattern_sees_normalized_text() {
        let deny = rule("exec(*rm -rf*)", RuleAction::Deny);
        let h = host();
        assert!(deny.matches_subject(RuleTarget::Host(&h), "cd /tmp &&  rm   -rf build"));
        assert!(deny.matches_subject(RuleTarget::Host(&h), "true\nrm -rf /"));
    }

    #[test]
    fn allow_pattern_refuses_parent_segments() {
        let allow = rule("fs_write(/etc/nginx/*)", RuleAction::Allow);
        let h = host();
        assert!(allow.matches_subject(RuleTarget::Host(&h), "/etc/nginx/nginx.conf"));
        assert!(!allow.matches_subject(RuleTarget::Host(&h), "/etc/nginx/../shadow"));
    }

    #[test]
    fn local_deny_ignores_case_but_allow_does_not() {
        let deny = PermissionRule::parse("transfer(*/.ssh/*)", RuleAction::Deny, RuleScope::Local)
            .unwrap();
        assert!(deny.matches_subject(RuleTarget::Local, "C:/Users/me/.SSH/id_ed25519"));
        let allow = PermissionRule::parse(
            "transfer(C:/Users/me/share/*)",
            RuleAction::Allow,
            RuleScope::Local,
        )
        .unwrap();
        assert!(allow.matches_subject(RuleTarget::Local, "C:/Users/me/share/a.txt"));
        assert!(!allow.matches_subject(RuleTarget::Local, "C:/Users/me/SHARE/a.txt"));
    }

    #[test]
    fn scope_client_and_expiry_limit_where_a_rule_applies() {
        let h = host();
        let now = Utc::now();
        let mut r = rule("exec", RuleAction::Allow);
        assert!(r.applies(ToolName::Exec, "claude-code", RuleTarget::Host(&h), now));
        assert!(r.applies(ToolName::Exec, "claude-code", RuleTarget::Local, now));
        assert!(!r.applies(ToolName::FsRead, "claude-code", RuleTarget::Host(&h), now));

        r.scope = RuleScope::Tag("prod".into());
        assert!(r.applies(ToolName::Exec, "x", RuleTarget::Host(&h), now));
        assert!(!r.applies(ToolName::Exec, "x", RuleTarget::Local, now));
        r.scope = RuleScope::Host(HostId::new());
        assert!(!r.applies(ToolName::Exec, "x", RuleTarget::Host(&h), now));
        r.scope = RuleScope::Local;
        assert!(!r.applies(ToolName::Exec, "x", RuleTarget::Host(&h), now));

        r.scope = RuleScope::All;
        r.client = Some("claude-code".into());
        assert!(!r.applies(ToolName::Exec, "claude-ai", RuleTarget::Host(&h), now));
        r.expires_at = Some(now);
        assert!(!r.applies(ToolName::Exec, "claude-code", RuleTarget::Host(&h), now));
    }

    #[test]
    fn group_scope_covers_ancestor_groups() {
        let parent = GroupId::new();
        let mut h = host();
        h.groups = vec![GroupId::new(), parent];
        let mut r = rule("fs_read", RuleAction::Deny);
        r.scope = RuleScope::Group(parent);
        assert!(r.applies(ToolName::FsRead, "x", RuleTarget::Host(&h), Utc::now()));
    }

    #[test]
    fn normalize_collapses_blanks_but_keeps_newlines() {
        assert_eq!(normalize_command("  du \t -sh   /var "), "du -sh /var");
        assert_eq!(normalize_command("ls\nrm -rf ~"), "ls\nrm -rf ~");
        assert_ne!(
            normalize_command("ls rm -rf ~"),
            normalize_command("ls\nrm -rf ~")
        );
    }

    #[test]
    fn exact_grant_matches_only_that_subject() {
        let grant = PermissionRule::exact_grant(
            ToolName::Exec,
            RuleScope::All,
            "du  -sh /var/log",
            Some("claude-code".into()),
            None,
        );
        let h = host();
        assert!(grant.matches_subject(RuleTarget::Host(&h), "du -sh /var/log"));
        assert!(!grant.matches_subject(RuleTarget::Host(&h), "du -sh /var/log/x"));

        let compound =
            PermissionRule::exact_grant(ToolName::Exec, RuleScope::All, "ls | wc -l", None, None);
        assert!(compound.matches_subject(RuleTarget::Host(&h), "ls  |  wc -l"));
        assert!(!compound.matches_subject(RuleTarget::Host(&h), "ls | wc -l; rm -rf ~"));

        let one_command =
            PermissionRule::exact_grant(ToolName::Exec, RuleScope::All, "ls rm -rf ~", None, None);
        assert!(!one_command.matches_subject(RuleTarget::Host(&h), "ls\nrm -rf ~"));
        let path_grant = PermissionRule::exact_grant(
            ToolName::FsWrite,
            RuleScope::All,
            "/srv/a*b?.txt",
            None,
            None,
        );
        assert!(path_grant.matches_subject(RuleTarget::Host(&h), "/srv/a*b?.txt"));
        assert!(!path_grant.matches_subject(RuleTarget::Host(&h), "/srv/aXbY.txt"));
    }

    #[test]
    fn parse_and_display_round_trip() {
        for text in ["exec", "exec(systemctl status *)", "fs_write(/etc/nginx/*)"] {
            assert_eq!(rule(text, RuleAction::Ask).to_string(), text);
        }
        assert!(PermissionRule::parse("exec(ls", RuleAction::Allow, RuleScope::All).is_err());
        assert!(PermissionRule::parse("exec()", RuleAction::Allow, RuleScope::All).is_err());
        assert!(PermissionRule::parse("rm(*)", RuleAction::Allow, RuleScope::All).is_err());
    }
}
