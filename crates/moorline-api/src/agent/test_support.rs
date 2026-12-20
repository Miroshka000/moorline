//! Builders shared by the policy and rules tests.

use crate::agent::{AgentMode, HostFacts, PermissionRule, RuleAction, RuleScope};
use crate::ids::HostId;

/// A local allow rule used by several tests.
pub(crate) const SHARE_RULE: &str = "transfer(C:/Users/me/share/*)";

pub(crate) fn host_facts(mode: AgentMode, tags: &[&str]) -> HostFacts {
    HostFacts {
        id: HostId::new(),
        mode,
        groups: vec![],
        tags: tags.iter().map(|t| (*t).to_owned()).collect(),
    }
}

pub(crate) fn rule(text: &str, action: RuleAction, scope: RuleScope) -> PermissionRule {
    PermissionRule::parse(text, action, scope).unwrap()
}
