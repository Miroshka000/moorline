use moorline_api::ids::GroupId;
use moorline_api::model::{Group, Host};
use std::collections::BTreeSet;

/// What the sidebar search narrows the hosts to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HostFilter {
    /// Words that must all appear in the label, address, user or tags (any case).
    pub query: String,
    pub tag: Option<String>,
}

impl HostFilter {
    pub fn matches(&self, host: &Host) -> bool {
        if let Some(tag) = &self.tag
            && !host.tags.iter().any(|t| t == tag)
        {
            return false;
        }
        let haystack = format!(
            "{} {} {} {}",
            host.label,
            host.address,
            host.username,
            host.tags.join(" ")
        )
        .to_lowercase();
        self.query
            .split_whitespace()
            .all(|word| haystack.contains(&word.to_lowercase()))
    }

    pub fn is_empty(&self) -> bool {
        self.query.trim().is_empty() && self.tag.is_none()
    }
}

/// One group heading and its hosts, as the sidebar lists them.
#[derive(Debug, Clone, PartialEq)]
pub struct HostSection {
    /// `None`: hosts outside any group, listed last.
    pub group: Option<GroupId>,
    pub title: String,
    /// Nesting level of the group (0 for top-level groups).
    pub depth: usize,
    pub hosts: Vec<Host>,
}

/// Groups in tree order (parents before children, siblings by `sort_index`, then name) with
/// their matching hosts sorted by label. Groups left without hosts after filtering are dropped.
pub fn host_sections(hosts: &[Host], groups: &[Group], filter: &HostFilter) -> Vec<HostSection> {
    let mut sections = Vec::new();
    for (group, depth) in groups_in_tree_order(groups) {
        let in_group = matching(hosts, filter, |h| h.group == Some(group.id));
        if !in_group.is_empty() {
            sections.push(HostSection {
                group: Some(group.id),
                title: group.name.clone(),
                depth,
                hosts: in_group,
            });
        }
    }
    let known: BTreeSet<GroupId> = groups.iter().map(|g| g.id).collect();
    let loose = matching(hosts, filter, |h| {
        h.group.is_none_or(|g| !known.contains(&g))
    });
    if !loose.is_empty() {
        sections.push(HostSection {
            group: None,
            title: String::new(),
            depth: 0,
            hosts: loose,
        });
    }
    sections
}

/// Every tag in use, sorted, for the tag filter.
pub fn all_tags(hosts: &[Host]) -> Vec<String> {
    let tags: BTreeSet<&String> = hosts.iter().flat_map(|h| &h.tags).collect();
    tags.into_iter().cloned().collect()
}

fn matching(hosts: &[Host], filter: &HostFilter, keep: impl Fn(&Host) -> bool) -> Vec<Host> {
    let mut found: Vec<Host> = hosts
        .iter()
        .filter(|h| keep(h) && filter.matches(h))
        .cloned()
        .collect();
    found.sort_by_key(|h| (h.label.to_lowercase(), h.id));
    found
}

/// Depth-first over the group tree. A group whose parent is missing counts as top level; groups
/// caught in a parent cycle follow as top level too, so their hosts never disappear.
fn groups_in_tree_order(groups: &[Group]) -> Vec<(&Group, usize)> {
    let known: BTreeSet<GroupId> = groups.iter().map(|g| g.id).collect();
    let mut ordered = Vec::new();
    let mut visited = BTreeSet::new();
    let roots = children_of(groups, |g| g.parent.is_none_or(|p| !known.contains(&p)));
    let everything = children_of(groups, |_| true);
    for root in roots.into_iter().chain(everything) {
        let mut stack = vec![(root, 0)];
        while let Some((group, depth)) = stack.pop() {
            if !visited.insert(group.id) {
                continue;
            }
            ordered.push((group, depth));
            let children = children_of(groups, |g| g.parent == Some(group.id));
            stack.extend(children.into_iter().rev().map(|g| (g, depth + 1)));
        }
    }
    ordered
}

fn children_of(groups: &[Group], keep: impl Fn(&Group) -> bool) -> Vec<&Group> {
    let mut children: Vec<&Group> = groups.iter().filter(|g| keep(g)).collect();
    children.sort_by_key(|g| (g.sort_index, g.name.to_lowercase(), g.id));
    children
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_testkit::fixtures::Fixtures;
    use moorline_testkit::fixtures::ids::{INFRA, PRODUCTION, STAGING_GROUP};
    use moorline_testkit::fixtures::new_host;

    fn labels(section: &HostSection) -> Vec<&str> {
        section.hosts.iter().map(|h| h.label.as_str()).collect()
    }

    #[test]
    fn hosts_are_listed_by_group_in_sort_order() {
        let fixtures = Fixtures::demo();
        let sections = host_sections(&fixtures.hosts, &fixtures.groups, &HostFilter::default());
        let groups: Vec<_> = sections.iter().map(|s| s.group).collect();
        assert_eq!(groups, [Some(PRODUCTION), Some(INFRA), Some(STAGING_GROUP)]);
        assert_eq!(labels(&sections[0]), ["db-1", "web-1", "web-2"]);
    }

    #[test]
    fn the_query_matches_any_field_and_drops_empty_groups() {
        let fixtures = Fixtures::demo();
        let filter = HostFilter {
            query: "DEPLOY web".to_owned(),
            tag: None,
        };
        let sections = host_sections(&fixtures.hosts, &fixtures.groups, &filter);
        let found: Vec<_> = sections.iter().flat_map(labels).collect();
        assert_eq!(found, ["web-1", "web-2", "staging"]);
    }

    #[test]
    fn the_tag_filter_is_exact() {
        let fixtures = Fixtures::demo();
        let filter = HostFilter {
            query: String::new(),
            tag: Some("db".to_owned()),
        };
        let sections = host_sections(&fixtures.hosts, &fixtures.groups, &filter);
        let found: Vec<_> = sections.iter().flat_map(labels).collect();
        assert_eq!(found, ["db-1"]);
        assert!(all_tags(&fixtures.hosts).contains(&"infra".to_owned()));
    }

    #[test]
    fn hosts_without_a_known_group_come_last() {
        let fixtures = Fixtures::demo();
        let mut hosts = fixtures.hosts.clone();
        hosts.push(new_host("adhoc", "192.0.2.10"));
        let mut orphan = new_host("orphan", "192.0.2.11");
        orphan.group = Some(GroupId::new());
        hosts.push(orphan);
        let sections = host_sections(&hosts, &fixtures.groups, &HostFilter::default());
        let last = sections.last().map(labels);
        assert_eq!(last, Some(vec!["adhoc", "orphan"]));
    }

    #[test]
    fn subgroups_follow_their_parent_and_cycles_end() {
        let parent = Group {
            id: GroupId::new(),
            name: "eu".into(),
            parent: None,
            sort_index: 0,
        };
        let child = Group {
            id: GroupId::new(),
            name: "eu-west".into(),
            parent: Some(parent.id),
            sort_index: 0,
        };
        let mut looped = Group {
            id: GroupId::new(),
            name: "loop".into(),
            parent: None,
            sort_index: 5,
        };
        looped.parent = Some(looped.id);
        let groups = vec![child.clone(), looped, parent.clone()];
        let order: Vec<_> = groups_in_tree_order(&groups)
            .into_iter()
            .map(|(g, depth)| (g.name.as_str(), depth))
            .collect();
        assert_eq!(order, [("eu", 0), ("eu-west", 1), ("loop", 0)]);
    }
}
