use moorline_api::agent::{PermissionRule, RuleAction, RuleScope};
use moorline_api::{KError, KResult};
use rust_i18n::t;

/// A rule as typed in the editor, before it is checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleDraft {
    /// `tool` or `tool(pattern)`.
    pub text: String,
    pub action: RuleAction,
    pub scope: RuleScope,
}

impl RuleDraft {
    /// The rule the draft describes, refused when it does not parse or is already in `existing`.
    pub fn check(&self, existing: &[PermissionRule]) -> KResult<PermissionRule> {
        let rule = PermissionRule::parse(&self.text, self.action, self.scope.clone())?;
        if existing.contains(&rule) {
            return Err(KError::Invalid(t!("rules.duplicate").into_owned()));
        }
        Ok(rule)
    }
}

/// Appends `rule` unless it is there already (order matters only within one action, see
/// `agent::rules`).
pub fn add_rule(rules: &mut Vec<PermissionRule>, rule: &PermissionRule) {
    if !rules.contains(rule) {
        rules.push(rule.clone());
    }
}

/// Removes every copy of `rule`.
pub fn drop_rule(rules: &mut Vec<PermissionRule>, rule: &PermissionRule) {
    rules.retain(|kept| kept != rule);
}

/// The audit line for a rule: `deny exec(rm *)`.
pub fn rule_summary(rule: &PermissionRule) -> String {
    format!("{} {rule}", action_key(rule.action))
}

/// The action as stored and audited (`allow`, `ask`, `deny`).
pub fn action_key(action: RuleAction) -> &'static str {
    match action {
        RuleAction::Allow => "allow",
        RuleAction::Ask => "ask",
        RuleAction::Deny => "deny",
    }
}

/// The action's name in the UI.
pub fn action_label(action: RuleAction) -> String {
    match action {
        RuleAction::Allow => t!("rules.allow"),
        RuleAction::Ask => t!("rules.ask"),
        RuleAction::Deny => t!("rules.deny"),
    }
    .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::agent::ToolName;

    fn draft(text: &str, action: RuleAction) -> RuleDraft {
        RuleDraft {
            text: text.to_owned(),
            action,
            scope: RuleScope::All,
        }
    }

    #[test]
    fn a_valid_rule_is_accepted() {
        let rule = draft("exec(systemctl status *)", RuleAction::Allow).check(&[]);
        let rule = rule.ok();
        assert_eq!(rule.as_ref().map(|r| r.tool), Some(ToolName::Exec));
        assert_eq!(
            rule.map(|r| rule_summary(&r)),
            Some("allow exec(systemctl status *)".to_owned())
        );
    }

    #[test]
    fn mistakes_are_explained() {
        for text in ["exec(ls", "rm_rf(*)", "exec()"] {
            let result = draft(text, RuleAction::Deny).check(&[]);
            assert!(matches!(result, Err(KError::Invalid(_))), "{text}");
        }
    }

    #[test]
    fn the_same_rule_is_not_accepted_twice() {
        let rule = draft("fs_read(/etc/shadow)", RuleAction::Deny);
        let Ok(first) = rule.check(&[]) else {
            panic!("a valid rule");
        };
        assert!(rule.check(std::slice::from_ref(&first)).is_err());
    }

    #[test]
    fn adding_and_dropping_are_idempotent() {
        let Ok(rule) = draft("exec", RuleAction::Ask).check(&[]) else {
            panic!("a valid rule");
        };
        let mut rules = Vec::new();
        add_rule(&mut rules, &rule);
        add_rule(&mut rules, &rule);
        assert_eq!(rules.len(), 1);
        drop_rule(&mut rules, &rule);
        drop_rule(&mut rules, &rule);
        assert!(rules.is_empty());
    }
}
