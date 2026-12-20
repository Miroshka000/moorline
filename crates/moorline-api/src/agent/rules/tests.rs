use super::*;
use crate::agent::test_support::{SHARE_RULE, host_facts, rule};
use crate::agent::{AgentMode, ToolName};
use crate::ids::{GroupId, HostId};
use chrono::Utc;

fn exact(subject: &RuleSubject) -> PermissionRule {
    rule(
        &format!("exec({})", subject.exact_pattern().unwrap()),
        RuleAction::Allow,
        RuleScope::All,
    )
}

#[test]
fn exec_allow_pattern_needs_a_simple_command() {
    let allow = rule(
        "exec(systemctl status *)",
        RuleAction::Allow,
        RuleScope::All,
    );
    let matches = |cmd: &str| allow.matches(&RuleSubject::command(cmd));
    assert!(matches("systemctl  status   nginx"));
    assert!(!matches("systemctl status x; rm -rf ~"));
    assert!(!matches("systemctl status x\nrm -rf ~"));
    let whole_tool = rule("exec", RuleAction::Allow, RuleScope::All);
    assert!(whole_tool.matches(&RuleSubject::command("ls; rm -rf ~")));
}

#[test]
fn exec_deny_pattern_sees_normalized_text() {
    let deny = rule("exec(*rm -rf*)", RuleAction::Deny, RuleScope::All);
    assert!(deny.matches(&RuleSubject::command("cd /tmp &&  rm   -rf build")));
    assert!(deny.matches(&RuleSubject::command("true\nrm -rf /")));
}

#[test]
fn paths_are_normalized_for_every_rule() {
    let deny = rule("fs_read(/etc/shadow)", RuleAction::Deny, RuleScope::All);
    for path in [
        "/etc/x/../shadow",
        "/../etc/shadow",
        "//etc/shadow",
        r"/etc\shadow",
    ] {
        assert!(deny.matches(&RuleSubject::path(path)), "{path}");
    }
    let allow = rule("fs_write(/etc/nginx/*)", RuleAction::Allow, RuleScope::All);
    assert!(allow.matches(&RuleSubject::path("/etc/nginx/nginx.conf")));
    assert!(allow.matches(&RuleSubject::path("/../etc/nginx/x")));
    assert!(!allow.matches(&RuleSubject::path("/etc/nginx/../shadow")));
    assert!(!allow.matches(&RuleSubject::path(r"/etc/nginx/..\..\shadow")));
}

#[test]
fn path_deny_ignores_case_but_allow_does_not() {
    let deny = rule("transfer(*/.ssh/*)", RuleAction::Deny, RuleScope::All);
    assert!(deny.matches(&RuleSubject::path("C:/Users/me/.SSH/id_ed25519")));
    assert!(deny.matches(&RuleSubject::path("/Users/me/.Ssh/id_rsa")));
    let allow = rule(SHARE_RULE, RuleAction::Allow, RuleScope::Local);
    assert!(allow.matches(&RuleSubject::path("C:/Users/me/share/a.txt")));
    assert!(!allow.matches(&RuleSubject::path("C:/Users/me/SHARE/a.txt")));
}

#[test]
fn scope_client_and_expiry_limit_where_a_rule_applies() {
    let h = host_facts(AgentMode::Ask, &["prod"]);
    let now = Utc::now();
    let mut r = rule("exec", RuleAction::Allow, RuleScope::All);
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
    let mut h = host_facts(AgentMode::Ask, &[]);
    h.groups = vec![GroupId::new(), parent];
    let r = rule("fs_read", RuleAction::Deny, RuleScope::Group(parent));
    assert!(r.applies(ToolName::FsRead, "x", RuleTarget::Host(&h), Utc::now()));
}

#[test]
fn exact_patterns_match_only_that_subject() {
    let grant = exact(&RuleSubject::command("du  -sh /var/log"));
    assert!(grant.matches(&RuleSubject::command("du -sh /var/log")));
    assert!(!grant.matches(&RuleSubject::command("du -sh /var/log/x")));

    let compound = exact(&RuleSubject::command("ls | wc -l"));
    assert!(compound.matches(&RuleSubject::command("ls | wc -l")));
    assert!(!compound.matches(&RuleSubject::command("ls  |  wc -l")));
    assert!(!compound.matches(&RuleSubject::command("ls | wc -l; rm -rf ~")));

    let one_command = exact(&RuleSubject::command("ls rm -rf ~"));
    assert!(!one_command.matches(&RuleSubject::command("ls\nrm -rf ~")));

    // With `<<-` a tab before EOF ends the heredoc and runs the next line; a space does not.
    let heredoc = exact(&RuleSubject::command("cat <<-EOF\nx\n EOF\nreboot\nEOF"));
    assert!(!heredoc.matches(&RuleSubject::command("cat <<-EOF\nx\n\tEOF\nreboot\nEOF")));

    let file = RuleSubject::path("/srv/a*b?.txt");
    let path_grant = rule(
        &format!("fs_write({})", file.exact_pattern().unwrap()),
        RuleAction::Allow,
        RuleScope::All,
    );
    assert!(path_grant.matches(&file));
    assert!(!path_grant.matches(&RuleSubject::path("/srv/aXbY.txt")));
}

#[test]
fn parse_and_display_round_trip() {
    for text in ["exec", "exec(systemctl status *)", "fs_write(/etc/nginx/*)"] {
        assert_eq!(
            rule(text, RuleAction::Ask, RuleScope::All).to_string(),
            text
        );
    }
    assert!(PermissionRule::parse("exec(ls", RuleAction::Allow, RuleScope::All).is_err());
    assert!(PermissionRule::parse("exec()", RuleAction::Allow, RuleScope::All).is_err());
    assert!(PermissionRule::parse("rm(*)", RuleAction::Allow, RuleScope::All).is_err());
}
