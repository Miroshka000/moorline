use crate::approvals::escape_hidden;
use moorline_api::agent::RuleScope;
use moorline_api::model::{Group, Host};
use rust_i18n::t;
use std::collections::BTreeSet;

/// Every scope a new rule can get: everywhere, this machine, each host, group and tag.
pub fn scope_choices(hosts: &[Host], groups: &[Group]) -> Vec<RuleScope> {
    let mut choices = vec![RuleScope::All, RuleScope::Local];
    let mut sorted_hosts: Vec<&Host> = hosts.iter().collect();
    sorted_hosts.sort_by_key(|h| (h.label.to_lowercase(), h.id));
    choices.extend(sorted_hosts.into_iter().map(|h| RuleScope::Host(h.id)));
    let mut sorted_groups: Vec<&Group> = groups.iter().collect();
    sorted_groups.sort_by_key(|g| (g.sort_index, g.name.to_lowercase(), g.id));
    choices.extend(sorted_groups.into_iter().map(|g| RuleScope::Group(g.id)));
    let tags: BTreeSet<&String> = hosts.iter().flat_map(|h| &h.tags).collect();
    choices.extend(tags.into_iter().map(|tag| RuleScope::Tag(tag.clone())));
    choices
}

/// How a scope reads in the rules list; unknown hosts and groups show their id.
pub fn scope_label(scope: &RuleScope, hosts: &[Host], groups: &[Group]) -> String {
    match scope {
        RuleScope::All => t!("rules.scope_all").into_owned(),
        RuleScope::Local => t!("rules.scope_local").into_owned(),
        RuleScope::Host(id) => {
            let name = hosts
                .iter()
                .find(|h| h.id == *id)
                .map_or_else(|| id.to_string(), |h| escape_hidden(&h.label));
            t!("rules.scope_host", host = name).into_owned()
        }
        RuleScope::Group(id) => {
            let name = groups
                .iter()
                .find(|g| g.id == *id)
                .map_or_else(|| id.to_string(), |g| escape_hidden(&g.name));
            t!("rules.scope_group", group = name).into_owned()
        }
        RuleScope::Tag(tag) => t!("rules.scope_tag", tag = escape_hidden(tag)).into_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_testkit::fixtures::Fixtures;
    use moorline_testkit::fixtures::ids::{PRODUCTION, WEB_1};

    #[test]
    fn choices_cover_everything_a_rule_can_name() {
        let fixtures = Fixtures::demo();
        let choices = scope_choices(&fixtures.hosts, &fixtures.groups);
        assert_eq!(choices[..2], [RuleScope::All, RuleScope::Local]);
        assert!(choices.contains(&RuleScope::Host(WEB_1)));
        assert!(choices.contains(&RuleScope::Group(PRODUCTION)));
        assert!(choices.contains(&RuleScope::Tag("prod".to_owned())));
        let tags = choices
            .iter()
            .filter(|c| matches!(c, RuleScope::Tag(_)))
            .count();
        assert_eq!(tags, 5, "db, infra, prod, staging, web: each once");
    }

    #[test]
    fn labels_name_hosts_and_groups() {
        let fixtures = Fixtures::demo();
        let label = scope_label(&RuleScope::Host(WEB_1), &fixtures.hosts, &fixtures.groups);
        assert!(label.contains("web-1"), "{label}");
        let label = scope_label(
            &RuleScope::Group(PRODUCTION),
            &fixtures.hosts,
            &fixtures.groups,
        );
        assert!(label.contains("Production"), "{label}");
    }
}
