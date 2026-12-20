use super::{
    AgentMode, AgentSettings, CallPart, Decision, DenyReason, HostFacts, LocalAccessMode,
    LocalPathKind, PolicyCall, ToolClass,
};
use crate::agent::{PermissionRule, RuleAction, RuleTarget};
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
        } => evaluate_remote(settings, call, host, *class, subject, now),
        CallPart::Local { path, kind } => evaluate_local(settings, call, path, *kind, now),
    }
}

fn evaluate_remote(
    settings: &AgentSettings,
    call: &PolicyCall,
    host: &HostFacts,
    class: ToolClass,
    subject: &str,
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
    if rule(RuleAction::Ask).is_some() {
        return Decision::Ask { grantable: false };
    }
    let bypass_skips_danger = host.mode == AgentMode::Bypass && !settings.dangerous_asks_in_bypass;
    if class == ToolClass::Dangerous && !bypass_skips_danger {
        return Decision::Ask { grantable: false };
    }
    if rule(RuleAction::Allow).is_some() {
        return Decision::Allow;
    }
    mode_default(host.mode, class)
}

fn evaluate_local(
    settings: &AgentSettings,
    call: &PolicyCall,
    path: &str,
    kind: LocalPathKind,
    now: DateTime<Utc>,
) -> Decision {
    let rule = |action| first_rule(settings, call, RuleTarget::Local, path, action, now);
    if let Some(deny) = rule(RuleAction::Deny) {
        return Decision::Deny(DenyReason::Rule(deny.to_string()));
    }
    match kind {
        LocalPathKind::MoorlineSecret => return Decision::Deny(DenyReason::MoorlineSecret),
        LocalPathKind::Sensitive => return Decision::Ask { grantable: false },
        LocalPathKind::Regular => {}
    }
    if rule(RuleAction::Ask).is_some() {
        return Decision::Ask { grantable: false };
    }
    if rule(RuleAction::Allow).is_some() {
        return Decision::Allow;
    }
    match settings.local_access {
        LocalAccessMode::Ask => Decision::Ask { grantable: true },
        LocalAccessMode::Auto => Decision::Allow,
    }
}

/// The mode's own answer. Reached only after hidden hosts, read-only refusals and Dangerous
/// questions were settled above.
fn mode_default(mode: AgentMode, class: ToolClass) -> Decision {
    let runs = class == ToolClass::Read
        || mode == AgentMode::Bypass
        || (mode == AgentMode::AutoEdits && class == ToolClass::Write);
    if runs {
        Decision::Allow
    } else {
        Decision::Ask { grantable: true }
    }
}

fn first_rule<'s>(
    settings: &'s AgentSettings,
    call: &PolicyCall,
    target: RuleTarget<'_>,
    subject: &str,
    action: RuleAction,
    now: DateTime<Utc>,
) -> Option<&'s PermissionRule> {
    settings.rules.iter().find(|rule| {
        rule.action == action
            && rule.applies(call.tool, &call.client, target, now)
            && rule.matches_subject(target, subject)
    })
}
