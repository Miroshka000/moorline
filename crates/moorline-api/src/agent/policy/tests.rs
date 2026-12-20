use super::*;
use crate::agent::{PermissionRule, RuleAction, RuleScope, ToolName};
use crate::ids::HostId;
use chrono::Utc;

const MODES: [AgentMode; 5] = [
    AgentMode::Hidden,
    AgentMode::ReadOnly,
    AgentMode::Ask,
    AgentMode::AutoEdits,
    AgentMode::Bypass,
];
const CLASSES: [ToolClass; 4] = [
    ToolClass::Read,
    ToolClass::Write,
    ToolClass::Exec,
    ToolClass::Dangerous,
];

fn host(mode: AgentMode) -> HostFacts {
    HostFacts {
        id: HostId::new(),
        mode,
        groups: vec![],
        tags: vec![],
    }
}

fn remote(tool: ToolName, mode: AgentMode, class: ToolClass, subject: &str) -> PolicyCall {
    PolicyCall {
        tool,
        client: "claude-code".into(),
        parts: vec![CallPart::Remote {
            host: host(mode),
            class,
            subject: subject.into(),
        }],
    }
}

fn local(kind: LocalPathKind, path: &str) -> CallPart {
    CallPart::Local {
        path: path.into(),
        kind,
        write: true,
    }
}

fn with_rules(rules: &[(&str, RuleAction)]) -> AgentSettings {
    AgentSettings {
        rules: rules
            .iter()
            .map(|(text, action)| PermissionRule::parse(text, *action, RuleScope::All).unwrap())
            .collect(),
        ..AgentSettings::default()
    }
}

const ALLOW: Decision = Decision::Allow;
const ASK: Decision = Decision::Ask { grantable: true };
const ASK_ONLY: Decision = Decision::Ask { grantable: false };
const HIDDEN: Decision = Decision::Deny(DenyReason::HostHidden);
const READ_ONLY: Decision = Decision::Deny(DenyReason::ReadOnly);

/// Expected decision without rules, for every mode × class.
fn expected(mode: AgentMode, class: ToolClass) -> Decision {
    use AgentMode as M;
    use ToolClass as C;
    match (mode, class) {
        (M::Hidden, _) => HIDDEN,
        (_, C::Read) => ALLOW,
        (M::ReadOnly, _) => READ_ONLY,
        (M::Ask, C::Write | C::Exec) => ASK,
        (M::Ask | M::AutoEdits | M::Bypass, C::Dangerous) => ASK_ONLY,
        (M::AutoEdits, C::Write) => ALLOW,
        (M::AutoEdits, C::Exec) => ASK,
        (M::Bypass, _) => ALLOW,
    }
}

#[test]
fn every_mode_and_class_without_rules() {
    let settings = AgentSettings::default();
    for mode in MODES {
        for class in CLASSES {
            let call = remote(ToolName::Exec, mode, class, "do something");
            assert_eq!(
                evaluate(&settings, &call, Utc::now()),
                expected(mode, class),
                "{mode:?} × {class:?}"
            );
        }
    }
}

#[test]
fn bypass_runs_dangerous_only_when_the_user_says_so() {
    let mut settings = AgentSettings::default();
    let call = remote(
        ToolName::Exec,
        AgentMode::Bypass,
        ToolClass::Dangerous,
        "reboot",
    );
    assert_eq!(evaluate(&settings, &call, Utc::now()), ASK_ONLY);
    settings.dangerous_asks_in_bypass = false;
    assert_eq!(evaluate(&settings, &call, Utc::now()), ALLOW);
}

#[test]
fn deny_beats_allow_and_ask_beats_allow() {
    let now = Utc::now();
    let s = with_rules(&[
        ("exec(rm *)", RuleAction::Deny),
        ("exec", RuleAction::Allow),
        ("exec(git push*)", RuleAction::Ask),
    ]);
    let call = |cmd| remote(ToolName::Exec, AgentMode::Ask, ToolClass::Exec, cmd);
    assert_eq!(
        evaluate(&s, &call("rm -rf /srv"), now),
        Decision::Deny(DenyReason::Rule("exec(rm *)".into()))
    );
    assert_eq!(evaluate(&s, &call("git push origin"), now), ASK_ONLY);
    assert_eq!(evaluate(&s, &call("make build"), now), ALLOW);
}

#[test]
fn allow_rules_do_not_lift_read_only_hidden_or_dangerous() {
    let now = Utc::now();
    let s = with_rules(&[("exec", RuleAction::Allow)]);
    let read_only = remote(ToolName::Exec, AgentMode::ReadOnly, ToolClass::Exec, "ls");
    assert_eq!(evaluate(&s, &read_only, now), READ_ONLY);
    let hidden = remote(ToolName::Exec, AgentMode::Hidden, ToolClass::Read, "ls");
    assert_eq!(evaluate(&s, &hidden, now), HIDDEN);
    let dangerous = remote(
        ToolName::Exec,
        AgentMode::AutoEdits,
        ToolClass::Dangerous,
        "x",
    );
    assert_eq!(evaluate(&s, &dangerous, now), ASK_ONLY);
}

#[test]
fn deny_rules_apply_even_in_bypass_and_to_reads() {
    let s = with_rules(&[("fs_read(/etc/shadow)", RuleAction::Deny)]);
    let call = remote(
        ToolName::FsRead,
        AgentMode::Bypass,
        ToolClass::Read,
        "/etc/shadow",
    );
    assert!(matches!(
        evaluate(&s, &call, Utc::now()),
        Decision::Deny(DenyReason::Rule(_))
    ));
}

#[test]
fn ask_rules_apply_in_bypass() {
    let s = with_rules(&[("service_action(*)", RuleAction::Ask)]);
    let call = remote(
        ToolName::ServiceAction,
        AgentMode::Bypass,
        ToolClass::Write,
        "nginx.service",
    );
    assert_eq!(evaluate(&s, &call, Utc::now()), ASK_ONLY);
}

#[test]
fn expired_grant_no_longer_allows() {
    let now = Utc::now();
    let mut s = AgentSettings::default();
    s.rules.push(PermissionRule::exact_grant(
        ToolName::Exec,
        RuleScope::All,
        "make build",
        Some("claude-code".into()),
        Some(now + chrono::Duration::minutes(10)),
    ));
    let call = remote(
        ToolName::Exec,
        AgentMode::Ask,
        ToolClass::Exec,
        "make build",
    );
    assert_eq!(evaluate(&s, &call, now), ALLOW);
    assert_eq!(
        evaluate(&s, &call, now + chrono::Duration::minutes(11)),
        ASK
    );
    let other_client = PolicyCall {
        client: "claude-ai".into(),
        ..call
    };
    assert_eq!(evaluate(&s, &other_client, now), ASK);
}

#[test]
fn local_paths_follow_access_mode_and_sensitivity() {
    let now = Utc::now();
    let mut s = AgentSettings::default();
    let call = |kind| PolicyCall {
        tool: ToolName::Transfer,
        client: "claude-code".into(),
        parts: vec![local(kind, "C:/Users/me/report.txt")],
    };
    assert_eq!(evaluate(&s, &call(LocalPathKind::Regular), now), ASK);
    s.local_access = LocalAccessMode::Auto;
    assert_eq!(evaluate(&s, &call(LocalPathKind::Regular), now), ALLOW);
    assert_eq!(evaluate(&s, &call(LocalPathKind::Sensitive), now), ASK_ONLY);
    assert_eq!(
        evaluate(&s, &call(LocalPathKind::MoorlineSecret), now),
        Decision::Deny(DenyReason::MoorlineSecret)
    );
}

#[test]
fn local_allow_rule_skips_the_question_but_not_for_sensitive_paths() {
    let now = Utc::now();
    let s = AgentSettings {
        rules: vec![
            PermissionRule::parse(
                "transfer(C:/Users/me/share/*)",
                RuleAction::Allow,
                RuleScope::Local,
            )
            .unwrap(),
        ],
        ..AgentSettings::default()
    };
    let call = |kind, path: &str| PolicyCall {
        tool: ToolName::Transfer,
        client: "x".into(),
        parts: vec![local(kind, path)],
    };
    let share = "C:/Users/me/share/a.txt";
    assert_eq!(
        evaluate(&s, &call(LocalPathKind::Regular, share), now),
        ALLOW
    );
    assert_eq!(
        evaluate(&s, &call(LocalPathKind::Sensitive, share), now),
        ASK_ONLY
    );
    let outside = "C:/Users/me/other.txt";
    assert_eq!(
        evaluate(&s, &call(LocalPathKind::Regular, outside), now),
        ASK
    );
}

#[test]
fn multi_part_call_takes_the_strictest_part() {
    let now = Utc::now();
    let s = AgentSettings {
        local_access: LocalAccessMode::Auto,
        ..AgentSettings::default()
    };
    let src = CallPart::Remote {
        host: host(AgentMode::Bypass),
        class: ToolClass::Read,
        subject: "/srv/a".into(),
    };
    let mut call = PolicyCall {
        tool: ToolName::Transfer,
        client: "x".into(),
        parts: vec![src.clone(), local(LocalPathKind::Regular, "C:/tmp/a")],
    };
    assert_eq!(evaluate(&s, &call, now), ALLOW);

    call.parts
        .push(local(LocalPathKind::Sensitive, "C:/Users/me/.ssh/x"));
    call.parts.push(CallPart::Remote {
        host: host(AgentMode::Ask),
        class: ToolClass::Write,
        subject: "/srv/b".into(),
    });
    assert_eq!(evaluate(&s, &call, now), ASK_ONLY);

    call.parts.push(CallPart::Remote {
        host: host(AgentMode::ReadOnly),
        class: ToolClass::Write,
        subject: "/srv/c".into(),
    });
    assert_eq!(evaluate(&s, &call, now), READ_ONLY);

    call.parts.push(CallPart::Remote {
        host: host(AgentMode::Hidden),
        class: ToolClass::Read,
        subject: "/srv/d".into(),
    });
    assert_eq!(evaluate(&s, &call, now), HIDDEN);
}

#[test]
fn call_without_parts_is_allowed() {
    let call = PolicyCall {
        tool: ToolName::HostsList,
        client: "x".into(),
        parts: vec![],
    };
    assert_eq!(
        evaluate(&AgentSettings::default(), &call, Utc::now()),
        ALLOW
    );
}
