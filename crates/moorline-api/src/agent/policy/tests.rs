use super::*;
use crate::agent::test_support::{SHARE_RULE, host_facts, rule};
use crate::agent::{RuleAction, RuleScope, ToolName};
use chrono::{Duration, Utc};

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

/// A decision with the grants reduced to "offered or not".
#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Allow,
    Ask,
    AskOnly,
    Deny(DenyReason),
}

fn outcome(decision: Decision) -> Outcome {
    match decision {
        Decision::Allow => Outcome::Allow,
        Decision::Ask { grants } if grants.is_empty() => Outcome::AskOnly,
        Decision::Ask { .. } => Outcome::Ask,
        Decision::Deny(reason) => Outcome::Deny(reason),
    }
}

const HIDDEN: Outcome = Outcome::Deny(DenyReason::HostHidden);
const READ_ONLY: Outcome = Outcome::Deny(DenyReason::ReadOnly);

fn remote_part(host: HostFacts, class: ToolClass, subject: RemoteSubject) -> CallPart {
    CallPart::Remote {
        host,
        class,
        subject,
    }
}

fn call(tool: ToolName, parts: Vec<CallPart>) -> PolicyCall {
    PolicyCall {
        tool,
        client: "claude-code".into(),
        parts,
    }
}

fn exec_on(mode: AgentMode, class: ToolClass, command: &str) -> PolicyCall {
    let part = remote_part(
        host_facts(mode, &[]),
        class,
        RemoteSubject::Command(command.into()),
    );
    call(ToolName::Exec, vec![part])
}

fn local(kind: LocalPathKind, path: &str) -> CallPart {
    CallPart::Local {
        path: path.into(),
        kind,
    }
}

fn with_rules(rules: &[(&str, RuleAction)]) -> AgentSettings {
    AgentSettings {
        rules: rules
            .iter()
            .map(|(text, action)| rule(text, *action, RuleScope::All))
            .collect(),
        ..AgentSettings::default()
    }
}

fn decide(settings: &AgentSettings, call: &PolicyCall) -> Outcome {
    outcome(evaluate(settings, call, Utc::now()))
}

/// Expected outcome without rules, for every mode × class.
fn expected(mode: AgentMode, class: ToolClass) -> Outcome {
    use AgentMode as M;
    use ToolClass as C;
    match (mode, class) {
        (M::Hidden, _) => HIDDEN,
        (_, C::Read) => Outcome::Allow,
        (M::ReadOnly, _) => READ_ONLY,
        (_, C::Dangerous) => Outcome::AskOnly,
        (M::Ask, _) | (M::AutoEdits, C::Exec) => Outcome::Ask,
        (M::AutoEdits, C::Write) | (M::Bypass, _) => Outcome::Allow,
    }
}

#[test]
fn every_mode_and_class_without_rules() {
    let settings = AgentSettings::default();
    for mode in MODES {
        for class in CLASSES {
            let got = decide(&settings, &exec_on(mode, class, "do something"));
            assert_eq!(got, expected(mode, class), "{mode:?} × {class:?}");
        }
    }
}

#[test]
fn bypass_runs_dangerous_only_when_the_user_says_so() {
    let mut settings = AgentSettings::default();
    let reboot = exec_on(AgentMode::Bypass, ToolClass::Dangerous, "reboot");
    assert_eq!(decide(&settings, &reboot), Outcome::AskOnly);
    settings.dangerous_asks_in_bypass = false;
    assert_eq!(decide(&settings, &reboot), Outcome::Allow);
}

#[test]
fn deny_beats_allow_and_ask_beats_allow() {
    let s = with_rules(&[
        ("exec(rm *)", RuleAction::Deny),
        ("exec", RuleAction::Allow),
        ("exec(git push*)", RuleAction::Ask),
    ]);
    let run = |cmd| decide(&s, &exec_on(AgentMode::Ask, ToolClass::Exec, cmd));
    assert_eq!(
        run("rm -rf /srv"),
        Outcome::Deny(DenyReason::Rule("exec(rm *)".into()))
    );
    assert_eq!(run("git push origin"), Outcome::AskOnly);
    assert_eq!(run("make build"), Outcome::Allow);
}

#[test]
fn allow_rules_do_not_lift_read_only_hidden_or_dangerous() {
    let s = with_rules(&[("exec", RuleAction::Allow)]);
    let run = |mode, class| decide(&s, &exec_on(mode, class, "ls"));
    assert_eq!(run(AgentMode::ReadOnly, ToolClass::Exec), READ_ONLY);
    assert_eq!(run(AgentMode::Hidden, ToolClass::Read), HIDDEN);
    assert_eq!(
        run(AgentMode::AutoEdits, ToolClass::Dangerous),
        Outcome::AskOnly
    );
}

#[test]
fn deny_rules_apply_in_bypass_to_reads_and_to_dotted_paths() {
    let s = with_rules(&[("fs_read(/etc/shadow)", RuleAction::Deny)]);
    for path in ["/etc/shadow", "/etc/ssh/../shadow", "/etc/./shadow"] {
        let part = remote_part(
            host_facts(AgentMode::Bypass, &[]),
            ToolClass::Read,
            RemoteSubject::Path(path.into()),
        );
        assert!(
            matches!(
                decide(&s, &call(ToolName::FsRead, vec![part])),
                Outcome::Deny(DenyReason::Rule(_))
            ),
            "{path}"
        );
    }
}

#[test]
fn ask_rules_apply_in_bypass() {
    let s = with_rules(&[("service_action(*)", RuleAction::Ask)]);
    let part = remote_part(
        host_facts(AgentMode::Bypass, &[]),
        ToolClass::Write,
        RemoteSubject::Name("nginx.service".into()),
    );
    assert_eq!(
        decide(&s, &call(ToolName::ServiceAction, vec![part])),
        Outcome::AskOnly
    );
}

#[test]
fn a_grant_from_a_question_lets_the_same_call_through_until_it_expires() {
    let now = Utc::now();
    let host = host_facts(AgentMode::Ask, &[]);
    let make = || {
        let subject = RemoteSubject::Command("make  build".into());
        call(
            ToolName::Exec,
            vec![remote_part(host.clone(), ToolClass::Exec, subject)],
        )
    };
    let Decision::Ask { grants } = evaluate(&AgentSettings::default(), &make(), now) else {
        panic!("Ask mode must ask");
    };
    assert_eq!(grants.len(), 1);
    assert_eq!(grants[0].scope, RuleScope::Host(host.id));
    let mut s = AgentSettings::default();
    let expires = now + Duration::minutes(10);
    s.rules.extend(
        grants
            .into_iter()
            .map(|g| g.into_rule(Some("claude-code".into()), Some(expires))),
    );

    assert_eq!(outcome(evaluate(&s, &make(), now)), Outcome::Allow);
    let later = now + Duration::minutes(11);
    assert_eq!(outcome(evaluate(&s, &make(), later)), Outcome::Ask);
    let other_client = PolicyCall {
        client: "claude-ai".into(),
        ..make()
    };
    assert_eq!(outcome(evaluate(&s, &other_client, now)), Outcome::Ask);
    let other_host = exec_on(AgentMode::Ask, ToolClass::Exec, "make build");
    assert_eq!(outcome(evaluate(&s, &other_host, now)), Outcome::Ask);
}

#[test]
fn a_path_above_its_root_is_never_offered_a_grant() {
    let part = remote_part(
        host_facts(AgentMode::Ask, &[]),
        ToolClass::Write,
        RemoteSubject::Path("/../etc/passwd".into()),
    );
    let decision = decide(
        &AgentSettings::default(),
        &call(ToolName::FsWrite, vec![part]),
    );
    assert_eq!(decision, Outcome::AskOnly);
}

#[test]
fn local_paths_follow_access_mode_lists_and_kind() {
    let mut s = AgentSettings::default();
    let copy = |path: &str, kind| call(ToolName::Transfer, vec![local(kind, path)]);
    let report = "C:/Users/me/report.txt";
    assert_eq!(
        decide(&s, &copy(report, LocalPathKind::Regular)),
        Outcome::Ask
    );
    s.local_access = LocalAccessMode::Auto;
    assert_eq!(
        decide(&s, &copy(report, LocalPathKind::Regular)),
        Outcome::Allow
    );
    assert_eq!(
        decide(&s, &copy("//server/share/x", LocalPathKind::Special)),
        Outcome::AskOnly
    );
    let key = "C:/Users/me/.ssh/id_ed25519";
    assert_eq!(
        decide(&s, &copy(key, LocalPathKind::Regular)),
        Outcome::AskOnly
    );
    let token = "C:/Users/me/AppData/Roaming/moorline/agent.token";
    assert_eq!(
        decide(&s, &copy(token, LocalPathKind::Regular)),
        Outcome::Deny(DenyReason::MoorlineSecret)
    );
    s.sensitive_paths.push("*/Secrets/*".into());
    let secret_note = "C:/Users/me/secrets/note.txt";
    assert_eq!(
        decide(&s, &copy(secret_note, LocalPathKind::Regular)),
        Outcome::AskOnly
    );
}

#[test]
fn local_allow_rule_skips_the_question_but_not_for_sensitive_paths() {
    let s = AgentSettings {
        rules: vec![rule(SHARE_RULE, RuleAction::Allow, RuleScope::Local)],
        ..AgentSettings::default()
    };
    let copy = |path: &str| {
        call(
            ToolName::Transfer,
            vec![local(LocalPathKind::Regular, path)],
        )
    };
    assert_eq!(decide(&s, &copy("C:/Users/me/share/a.txt")), Outcome::Allow);
    assert_eq!(
        decide(&s, &copy("C:/Users/me/share/.env")),
        Outcome::AskOnly
    );
    assert_eq!(decide(&s, &copy("C:/Users/me/other.txt")), Outcome::Ask);
}

#[test]
fn multi_part_call_takes_the_strictest_part() {
    let s = AgentSettings {
        local_access: LocalAccessMode::Auto,
        ..AgentSettings::default()
    };
    let remote = |mode, class, path: &str| {
        remote_part(
            host_facts(mode, &[]),
            class,
            RemoteSubject::Path(path.into()),
        )
    };
    let mut transfer = call(
        ToolName::Transfer,
        vec![
            remote(AgentMode::Bypass, ToolClass::Read, "/srv/a"),
            local(LocalPathKind::Regular, "C:/tmp/a"),
        ],
    );
    assert_eq!(decide(&s, &transfer), Outcome::Allow);

    transfer
        .parts
        .push(remote(AgentMode::Ask, ToolClass::Write, "/srv/b"));
    assert_eq!(decide(&s, &transfer), Outcome::Ask);

    transfer
        .parts
        .push(local(LocalPathKind::Regular, "C:/Users/me/.ssh/x"));
    assert_eq!(decide(&s, &transfer), Outcome::AskOnly);

    transfer
        .parts
        .push(remote(AgentMode::ReadOnly, ToolClass::Write, "/srv/c"));
    assert_eq!(decide(&s, &transfer), READ_ONLY);

    transfer
        .parts
        .push(remote(AgentMode::Hidden, ToolClass::Read, "/srv/d"));
    assert_eq!(decide(&s, &transfer), HIDDEN);
}

#[test]
fn grants_of_two_asking_parts_are_combined() {
    let ask = |path: &str| {
        remote_part(
            host_facts(AgentMode::Ask, &[]),
            ToolClass::Write,
            RemoteSubject::Path(path.into()),
        )
    };
    let transfer = call(ToolName::Transfer, vec![ask("/srv/a"), ask("/srv/b")]);
    let Decision::Ask { grants } = evaluate(&AgentSettings::default(), &transfer, Utc::now())
    else {
        panic!("both parts ask");
    };
    let patterns: Vec<_> = grants.iter().map(|g| g.pattern.as_str()).collect();
    assert_eq!(patterns, ["/srv/a", "/srv/b"]);
}

#[test]
fn call_without_parts_is_allowed() {
    let listing = call(ToolName::HostsList, vec![]);
    assert_eq!(decide(&AgentSettings::default(), &listing), Outcome::Allow);
}
