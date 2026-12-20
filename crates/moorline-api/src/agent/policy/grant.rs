use crate::agent::{PermissionRule, RuleAction, RuleScope, ToolName};
use chrono::{DateTime, Utc};

/// An exact allow rule offered with a question: what "for 10 minutes" and "always" save.
/// Built by [`super::evaluate`] for the part that asked, with that part's host or `Local` scope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grant {
    pub tool: ToolName,
    pub scope: RuleScope,
    /// Escaped glob that matches only the subject that asked.
    pub pattern: String,
}

impl Grant {
    /// "For N minutes": bound to the client that asked. "Always": `client = None`, no expiry.
    pub fn into_rule(
        self,
        client: Option<String>,
        expires_at: Option<DateTime<Utc>>,
    ) -> PermissionRule {
        PermissionRule {
            tool: self.tool,
            pattern: Some(self.pattern),
            action: RuleAction::Allow,
            scope: self.scope,
            client,
            expires_at,
        }
    }
}
