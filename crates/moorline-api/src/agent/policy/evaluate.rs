use super::{
    AgentMode, AgentSettings, AskReason, BUILTIN_SENSITIVE_PATHS, CallPart, Decision, DenyReason,
    Grant, HostFacts, LocalAccessMode, LocalPathKind, MOORLINE_SECRET_PATHS, PolicyCall,
    REMOTE_CODE_PATHS, ToolClass,
};
use crate::agent::{PermissionRule, RuleAction, RuleScope, RuleSubject, RuleTarget, ToolName};
use chrono::{DateTime, Utc};

/// Decide one call. Pure: same settings, call and time give the same answer.
pub fn evaluate(settings: &AgentSettings, call: &PolicyCall, now: DateTime<Utc>) -> Decision {
    let checker = Checker {
        settings,
        call,
        now,
    };
    call.parts
        .iter()
        .map(|part| checker.part(part))
        .fold(Decision::Allow, Decision::stricter)
}

/// What a part's path is to the call: the path it names, or one inside a folder it copies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Named,
    Entry,
}

/// The checks of one call.
struct Checker<'a> {
    settings: &'a AgentSettings,
    call: &'a PolicyCall,
    now: DateTime<Utc>,
}

impl Checker<'_> {
    fn part(&self, part: &CallPart) -> Decision {
        match part {
            CallPart::Remote {
                host,
                class,
                subject,
                entries,
            } => {
                let named = self.remote(host, *class, &subject.prepare(), Role::Named);
                entries
                    .iter()
                    .map(|path| self.remote(host, *class, &RuleSubject::path(path), Role::Entry))
                    .fold(named, Decision::stricter)
            }
            CallPart::Local {
                path,
                kind,
                entries,
            } => {
                let named = self.local(path, *kind, Role::Named);
                entries
                    .iter()
                    .map(|entry| self.local(&entry.path, entry.kind, Role::Entry))
                    .fold(named, Decision::stricter)
            }
        }
    }

    fn remote(
        &self,
        host: &HostFacts,
        class: ToolClass,
        subject: &RuleSubject,
        role: Role,
    ) -> Decision {
        if let Some(settled) = self.remote_gates(host, class, subject) {
            return settled;
        }
        let code_path = class == ToolClass::Write
            && subject.is_path()
            && matches_any(subject, REMOTE_CODE_PATHS);
        if role == Role::Entry && !code_path {
            return Decision::Allow;
        }
        let class = if code_path { ToolClass::Exec } else { class };
        if self.allowed(RuleTarget::Host(host), subject) || mode_runs(host.mode, class) {
            return Decision::Allow;
        }
        let mut reasons = Vec::new();
        if code_path {
            reasons.push(AskReason::CodePath(subject.text().to_owned()));
        }
        match role {
            Role::Named => self.ask_with_grant(RuleScope::Host(host.id), subject, reasons),
            Role::Entry => Decision::Ask {
                grants: Vec::new(),
                reasons,
            },
        }
    }

    /// Hidden hosts, deny rules, read-only hosts, Dangerous calls and ask rules: what settles a
    /// remote part before allow rules and the mode are looked at.
    fn remote_gates(
        &self,
        host: &HostFacts,
        class: ToolClass,
        subject: &RuleSubject,
    ) -> Option<Decision> {
        if host.mode == AgentMode::Hidden {
            return Some(Decision::Deny(DenyReason::HostHidden));
        }
        let target = RuleTarget::Host(host);
        let tools = self.wide_tools(class, subject);
        if let Some(deny) = self.first_rule(RuleAction::Deny, &tools, target, subject) {
            return Some(Decision::Deny(DenyReason::Rule(deny.to_string())));
        }
        if host.mode == AgentMode::ReadOnly && class != ToolClass::Read {
            return Some(Decision::Deny(DenyReason::ReadOnly));
        }
        let bypass_runs_danger =
            host.mode == AgentMode::Bypass && !self.settings.dangerous_asks_in_bypass;
        if class == ToolClass::Dangerous && !bypass_runs_danger {
            return Some(Decision::ask(AskReason::Dangerous));
        }
        self.first_rule(RuleAction::Ask, &tools, target, subject)
            .map(|ask| Decision::ask(AskReason::Rule(ask.to_string())))
    }

    /// `path` is canonical; questions show it as is (a UNC path keeps its leading `//`).
    fn local(&self, path: &str, kind: LocalPathKind, role: Role) -> Decision {
        let subject = &RuleSubject::path(path);
        let tools = [self.call.tool];
        if let Some(deny) = self.first_rule(RuleAction::Deny, &tools, RuleTarget::Local, subject) {
            return Decision::Deny(DenyReason::Rule(deny.to_string()));
        }
        if kind == LocalPathKind::Moorline || matches_any(subject, MOORLINE_SECRET_PATHS) {
            return Decision::Deny(DenyReason::MoorlineFiles);
        }
        let sensitive = kind == LocalPathKind::Special
            || matches_any(subject, BUILTIN_SENSITIVE_PATHS)
            || matches_any(subject, &self.settings.sensitive_paths);
        if sensitive {
            return Decision::ask(AskReason::SensitivePath(path.to_owned()));
        }
        if let Some(ask) = self.first_rule(RuleAction::Ask, &tools, RuleTarget::Local, subject) {
            return Decision::ask(AskReason::Rule(ask.to_string()));
        }
        let auto = self.settings.local_access == LocalAccessMode::Auto;
        if role == Role::Entry || auto || self.allowed(RuleTarget::Local, subject) {
            return Decision::Allow;
        }
        self.ask_with_grant(RuleScope::Local, subject, Vec::new())
    }

    /// Tools whose deny and ask rules cover this part: the call's own, and `fs_read` or
    /// `fs_write` when another file tool reads or changes a path.
    fn wide_tools(&self, class: ToolClass, subject: &RuleSubject) -> [ToolName; 2] {
        let tool = self.call.tool;
        let file_tool = matches!(
            tool,
            ToolName::FsList
                | ToolName::FsRead
                | ToolName::FsWrite
                | ToolName::FsOp
                | ToolName::Transfer
                | ToolName::Logs
        );
        if !file_tool || !subject.is_path() {
            return [tool, tool];
        }
        let family = if class == ToolClass::Read {
            ToolName::FsRead
        } else {
            ToolName::FsWrite
        };
        [tool, family]
    }

    /// Allow rules and grants cover only their own tool.
    fn allowed(&self, target: RuleTarget<'_>, subject: &RuleSubject) -> bool {
        self.first_rule(RuleAction::Allow, &[self.call.tool], target, subject)
            .is_some()
    }

    /// A question that offers an exact grant for this part, when one could ever match.
    fn ask_with_grant(
        &self,
        scope: RuleScope,
        subject: &RuleSubject,
        reasons: Vec<AskReason>,
    ) -> Decision {
        let grants = subject
            .exact_pattern()
            .map(|pattern| Grant {
                tool: self.call.tool,
                scope,
                pattern,
            })
            .into_iter()
            .collect();
        Decision::Ask { grants, reasons }
    }

    fn first_rule(
        &self,
        action: RuleAction,
        tools: &[ToolName],
        target: RuleTarget<'_>,
        subject: &RuleSubject,
    ) -> Option<&PermissionRule> {
        self.settings.rules.iter().find(|rule| {
            rule.action == action
                && tools
                    .iter()
                    .any(|&tool| rule.applies(tool, &self.call.client, target, self.now))
                && rule.matches(subject)
        })
    }
}

/// The mode's own answer, after hidden hosts, read-only refusals and questions were settled.
fn mode_runs(mode: AgentMode, class: ToolClass) -> bool {
    class == ToolClass::Read
        || mode == AgentMode::Bypass
        || (mode == AgentMode::AutoEdits && class == ToolClass::Write)
}

/// Does the subject match one of the built-in or user lists (loosely, like deny rules)?
fn matches_any<P: AsRef<str>>(subject: &RuleSubject, patterns: &[P]) -> bool {
    patterns.iter().any(|p| subject.matches_loosely(p.as_ref()))
}
