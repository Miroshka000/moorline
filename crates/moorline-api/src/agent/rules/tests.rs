use super::*;
use crate::agent::{AgentMode, HostFacts, ToolName};
use crate::ids::{GroupId, HostId};
use chrono::Utc;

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
    let deny =
        PermissionRule::parse("transfer(*/.ssh/*)", RuleAction::Deny, RuleScope::Local).unwrap();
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
