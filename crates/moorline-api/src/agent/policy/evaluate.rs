use super::{
    AgentMode, AgentSettings, BUILTIN_SENSITIVE_PATHS, CallPart, Decision, DenyReason, Grant,
    HostFacts, LocalAccessMode, LocalPathKind, MOORLINE_SECRET_PATHS, PolicyCall, ToolClass,
};
use crate::agent::{PermissionRule, RuleAction, RuleScope, RuleSubject, RuleTarget};
use chrono::{DateTime, Utc};

/// Decide one call. Pure: same settings, call and time give the same answer.
pub fn evaluate(settings: &AgentSettings, call: &PolicyCall, now: DateTime<Utc>) -> Decision {
    call.parts
        .iter()
        .map(|part| evaluate_part(settings, call, part, now))
        .fold(Decision::Allow, Decision::stricter)
}

fn evaluate_part(
    settings: &AgentSettings,
    call: &PolicyCall,
    part: &CallPart,
    now: DateTime<Utc>,
) -> Decision {
    match part {
        CallPart::Remote {
            host,
            class,
            subject,
        } => evaluate_remote(settings, call, host, *class, &subject.prepare(), now),
        CallPart::Local { path, kind } => {
            evaluate_local(settings, call, &RuleSubject::local_path(path), *kind, now)
        }
    }
}

fn evaluate_remote(
    settings: &AgentSettings,
    call: &PolicyCall,
    host: &HostFacts,
    class: ToolClass,
    subject: &RuleSubject,
    now: DateTime<Utc>,
) -> Decision {
    if host.mode == AgentMode::Hidden {
        return Decision::Deny(DenyReason::HostHidden);
    }
    let target = RuleTarget::Host(host);
    let rule = |action| first_rule(settings, call, target, subject, action, now);
    if let Some(deny) = rule(RuleAction::Deny) {
        return Decision::Deny(DenyReason::Rule(deny.to_string()));
    }
    if host.mode == AgentMode::ReadOnly && class != ToolClass::Read {
        return Decision::Deny(DenyReason::ReadOnly);
    }
    let bypass_skips_danger = host.mode == AgentMode::Bypass && !settings.dangerous_asks_in_bypass;
    let dangerous_asks = class == ToolClass::Dangerous && !bypass_skips_danger;
    if dangerous_asks || rule(RuleAction::Ask).is_some() {
        return Decision::ask_only();
    }
    if rule(RuleAction::Allow).is_some() || mode_runs(host.mode, class) {
        return Decision::Allow;
    }
    ask_with_grant(call, RuleScope::Host(host.id), subject)
}

fn evaluate_local(
    settings: &AgentSettings,
    call: &PolicyCall,
    subject: &RuleSubject,
    kind: LocalPathKind,
    now: DateTime<Utc>,
) -> Decision {
    let rule = |action| first_rule(settings, call, RuleTarget::Local, subject, action, now);
    if let Some(deny) = rule(RuleAction::Deny) {
        return Decision::Deny(DenyReason::Rule(deny.to_string()));
    }
    if MOORLINE_SECRET_PATHS
        .iter()
        .any(|p| subject.matches_loosely(p))
    {
        return Decision::Deny(DenyReason::MoorlineSecret);
    }
    let sensitive = kind == LocalPathKind::Special
        || BUILTIN_SENSITIVE_PATHS
            .iter()
            .any(|p| subject.matches_loosely(p))
        || settings
            .sensitive_paths
            .iter()
            .any(|p| subject.matches_loosely(p));
    if sensitive || rule(RuleAction::Ask).is_some() {
        return Decision::ask_only();
    }
    if rule(RuleAction::Allow).is_some() || settings.local_access == LocalAccessMode::Auto {
        return Decision::Allow;
    }
    ask_with_grant(call, RuleScope::Local, subject)
}

/// The mode's own answer, after hidden hosts, read-only refusals and questions were settled.
fn mode_runs(mode: AgentMode, class: ToolClass) -> bool {
    class == ToolClass::Read
        || mode == AgentMode::Bypass
        || (mode == AgentMode::AutoEdits && class == ToolClass::Write)
}

/// A question that offers an exact grant for this part, when one could ever match.
fn ask_with_grant(call: &PolicyCall, scope: RuleScope, subject: &RuleSubject) -> Decision {
    let Some(pattern) = subject.exact_pattern() else {
        return Decision::ask_only();
    };
    Decision::Ask {
        grants: vec![Grant {
            tool: call.tool,
            scope,
            pattern,
        }],
    }
}

fn first_rule<'s>(
    settings: &'s AgentSettings,
    call: &PolicyCall,
    target: RuleTarget<'_>,
    subject: &RuleSubject,
    action: RuleAction,
    now: DateTime<Utc>,
) -> Option<&'s PermissionRule> {
    settings.rules.iter().find(|rule| {
        rule.action == action
            && rule.applies(call.tool, &call.client, target, now)
            && rule.matches(subject)
    })
}
