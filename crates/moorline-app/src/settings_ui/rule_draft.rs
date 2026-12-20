use moorline_api::agent::{AgentSettings, PermissionRule, RuleAction, RuleScope};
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
    /// Checks the draft and adds it to the end of `settings.rules` (order matters only within
    /// one action, see `agent::rules`). Returns the rule as it will be saved.
    pub fn add_to(&self, settings: &mut AgentSettings) -> KResult<PermissionRule> {
        let rule = PermissionRule::parse(&self.text, self.action, self.scope.clone())?;
        if settings.rules.contains(&rule) {
            return Err(KError::Invalid(t!("rules.duplicate").into_owned()));
        }
        settings.rules.push(rule.clone());
        Ok(rule)
    }
}

/// Removes the rule at `index`; `None` when there is none.
pub fn remove_rule(settings: &mut AgentSettings, index: usize) -> Option<PermissionRule> {
    (index < settings.rules.len()).then(|| settings.rules.remove(index))
}

/// The audit line for a rule: `deny exec(rm *)`.
pub fn rule_summary(rule: &PermissionRule) -> String {
    format!("{} {rule}", action_key(rule.action))
}

pub fn action_key(action: RuleAction) -> &'static str {
    match action {
        RuleAction::Allow => "allow",
        RuleAction::Ask => "ask",
        RuleAction::Deny => "deny",
    }
}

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
    fn a_valid_rule_is_appended() {
        let mut settings = AgentSettings::default();
        let rule = draft("exec(systemctl status *)", RuleAction::Allow).add_to(&mut settings);
        let rule = rule.ok();
        assert_eq!(rule.as_ref().map(|r| r.tool), Some(ToolName::Exec));
        assert_eq!(settings.rules.len(), 1);
        assert_eq!(
            rule.map(|r| rule_summary(&r)),
            Some("allow exec(systemctl status *)".to_owned())
        );
    }

    #[test]
    fn mistakes_are_explained_and_nothing_is_added() {
        let mut settings = AgentSettings::default();
        for text in ["exec(ls", "rm_rf(*)", "exec()"] {
            let result = draft(text, RuleAction::Deny).add_to(&mut settings);
            assert!(matches!(result, Err(KError::Invalid(_))), "{text}");
        }
        assert!(settings.rules.is_empty());
    }

    #[test]
    fn the_same_rule_is_not_added_twice() {
        let mut settings = AgentSettings::default();
        let rule = draft("fs_read(/etc/shadow)", RuleAction::Deny);
        assert!(rule.add_to(&mut settings).is_ok());
        assert!(rule.add_to(&mut settings).is_err());
        assert_eq!(settings.rules.len(), 1);
    }

    #[test]
    fn rules_are_removed_by_position() {
        let mut settings = AgentSettings::default();
        draft("exec", RuleAction::Ask).add_to(&mut settings).ok();
        assert!(remove_rule(&mut settings, 3).is_none());
        assert_eq!(
            remove_rule(&mut settings, 0).map(|r| r.tool),
            Some(ToolName::Exec)
        );
        assert!(settings.rules.is_empty());
    }
}
