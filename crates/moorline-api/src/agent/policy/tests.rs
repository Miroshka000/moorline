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
        Decision::Ask { grants, .. } if grants.is_empty() => Outcome::AskOnly,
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
        entries: vec![],
    }
}

fn remote_path(mode: AgentMode, class: ToolClass, path: &str) -> CallPart {
    remote_part(
        host_facts(mode, &[]),
        class,
        RemoteSubject::Path(path.into()),
    )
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
        entries: vec![],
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
    for path in [
        "/etc/shadow",
        "/etc/ssh/../shadow",
        "/etc/./shadow",
        "/../etc/shadow",
        "//etc/shadow",
    ] {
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
    let Decision::Ask { grants, .. } = evaluate(&AgentSettings::default(), &make(), now) else {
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
fn a_path_above_its_root_is_the_path_from_the_root() {
    let write = || {
        call(
            ToolName::FsWrite,
            vec![remote_path(
                AgentMode::Ask,
                ToolClass::Write,
                "/../etc/motd",
            )],
        )
    };
    let Decision::Ask { grants, .. } = evaluate(&AgentSettings::default(), &write(), Utc::now())
    else {
        panic!("Ask mode must ask");
    };
    assert_eq!(grants[0].pattern, "/etc/motd");
    let s = with_rules(&[("fs_write(/etc/motd)", RuleAction::Deny)]);
    assert!(matches!(decide(&s, &write()), Outcome::Deny(_)));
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
        Outcome::Deny(DenyReason::MoorlineFiles)
    );
    let profile = "C:/Users/me/AppData/Roaming/moorline/profiles/vim.toml";
    assert_eq!(
        decide(&s, &copy(profile, LocalPathKind::Moorline)),
        Outcome::Deny(DenyReason::MoorlineFiles)
    );
    let repo_file = "E:/Projects/moorline/src/main.rs";
    assert_eq!(
        decide(&s, &copy(repo_file, LocalPathKind::Regular)),
        Outcome::Allow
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
    let Decision::Ask { grants, .. } = evaluate(&AgentSettings::default(), &transfer, Utc::now())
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

#[test]
fn fs_read_and_fs_write_deny_rules_cover_other_file_tools() {
    let s = with_rules(&[
        ("fs_read(/etc/shadow)", RuleAction::Deny),
        ("fs_write(/etc/*)", RuleAction::Deny),
    ]);
    let bypass = |class, path: &str| remote_path(AgentMode::Bypass, class, path);
    let denied = |tool, part| matches!(decide(&s, &call(tool, vec![part])), Outcome::Deny(_));
    assert!(denied(
        ToolName::Transfer,
        bypass(ToolClass::Read, "/etc/shadow")
    ));
    assert!(denied(
        ToolName::Logs,
        bypass(ToolClass::Read, "/etc/shadow")
    ));
    assert!(denied(
        ToolName::Transfer,
        bypass(ToolClass::Write, "/etc/hosts")
    ));
    assert!(denied(
        ToolName::FsOp,
        bypass(ToolClass::Write, "/etc/hosts")
    ));
    assert!(!denied(
        ToolName::Transfer,
        bypass(ToolClass::Read, "/etc/hosts")
    ));
    let unit = remote_part(
        host_facts(AgentMode::Bypass, &[]),
        ToolClass::Read,
        RemoteSubject::Name("shadow".into()),
    );
    let whole_tool = with_rules(&[("fs_read", RuleAction::Deny)]);
    assert_eq!(
        decide(&whole_tool, &call(ToolName::Logs, vec![unit])),
        Outcome::Allow
    );
}

#[test]
fn file_tool_allow_rules_cover_only_their_own_tool() {
    let s = with_rules(&[("fs_write(/srv/*)", RuleAction::Allow)]);
    let part = || remote_path(AgentMode::Ask, ToolClass::Write, "/srv/a");
    assert_eq!(
        decide(&s, &call(ToolName::FsWrite, vec![part()])),
        Outcome::Allow
    );
    assert_eq!(
        decide(&s, &call(ToolName::FsOp, vec![part()])),
        Outcome::Ask
    );
}

#[test]
fn writes_to_code_paths_count_as_exec() {
    let s = AgentSettings::default();
    let write = |mode, path: &str| {
        evaluate(
            &s,
            &call(
                ToolName::FsWrite,
                vec![remote_path(mode, ToolClass::Write, path)],
            ),
            Utc::now(),
        )
    };
    let cron = write(AgentMode::AutoEdits, "/etc/cron.d/backup");
    assert!(cron.grantable(), "{cron:?}");
    let Decision::Ask { reasons, .. } = cron else {
        panic!("a cron file asks in AutoEdits");
    };
    assert_eq!(reasons, [AskReason::CodePath("/etc/cron.d/backup".into())]);
    for path in [
        "/root/.ssh/authorized_keys",
        "/home/u/.bashrc",
        "/etc/Sudoers.d/x",
    ] {
        assert!(write(AgentMode::AutoEdits, path).grantable(), "{path}");
    }
    assert_eq!(
        write(AgentMode::AutoEdits, "/srv/app/index.html"),
        Decision::Allow
    );
    assert_eq!(
        write(AgentMode::Bypass, "/etc/cron.d/backup"),
        Decision::Allow
    );
    let read = call(
        ToolName::FsRead,
        vec![remote_path(
            AgentMode::AutoEdits,
            ToolClass::Read,
            "/etc/cron.d/backup",
        )],
    );
    assert_eq!(decide(&s, &read), Outcome::Allow);
}

fn local_folder(path: &str, entries: &[(&str, LocalPathKind)]) -> CallPart {
    CallPart::Local {
        path: path.into(),
        kind: LocalPathKind::Regular,
        entries: entries
            .iter()
            .map(|(path, kind)| LocalEntry {
                path: (*path).into(),
                kind: *kind,
            })
            .collect(),
    }
}

#[test]
fn entries_of_a_local_folder_only_make_it_stricter() {
    let auto = AgentSettings {
        local_access: LocalAccessMode::Auto,
        ..AgentSettings::default()
    };
    let upload = |entries: &[(&str, LocalPathKind)]| {
        call(
            ToolName::Transfer,
            vec![local_folder("C:/Users/me/proj", entries)],
        )
    };
    let code = ("C:/Users/me/proj/src/main.rs", LocalPathKind::Regular);
    assert_eq!(decide(&auto, &upload(&[code])), Outcome::Allow);

    let env = ("C:/Users/me/proj/.env", LocalPathKind::Regular);
    assert_eq!(
        evaluate(&auto, &upload(&[code, env]), Utc::now()),
        Decision::ask(AskReason::SensitivePath("C:/Users/me/proj/.env".into()))
    );
    let vault = ("C:/Users/me/proj/link-to-vault", LocalPathKind::Moorline);
    assert_eq!(
        decide(&auto, &upload(&[code, vault])),
        Outcome::Deny(DenyReason::MoorlineFiles)
    );
    // In Ask mode the folder itself asks and stays grantable while nothing inside objects.
    let ask = AgentSettings::default();
    assert_eq!(decide(&ask, &upload(&[code])), Outcome::Ask);
    assert_eq!(decide(&ask, &upload(&[code, env])), Outcome::AskOnly);
}

#[test]
fn entries_of_a_remote_folder_meet_deny_rules_and_code_paths() {
    let folder = |mode, class, path: &str, entries: &[&str]| CallPart::Remote {
        host: host_facts(mode, &[]),
        class,
        subject: RemoteSubject::Path(path.into()),
        entries: entries.iter().map(|e| (*e).to_owned()).collect(),
    };
    let s = with_rules(&[("fs_read(/etc/shadow)", RuleAction::Deny)]);
    let download = folder(
        AgentMode::Bypass,
        ToolClass::Read,
        "/etc",
        &["/etc/hosts", "/etc/shadow"],
    );
    assert!(matches!(
        decide(&s, &call(ToolName::Transfer, vec![download])),
        Outcome::Deny(DenyReason::Rule(_))
    ));

    let deploy = |entries: &[&str]| {
        call(
            ToolName::Transfer,
            vec![folder(
                AgentMode::AutoEdits,
                ToolClass::Write,
                "/home/u",
                entries,
            )],
        )
    };
    let plain = AgentSettings::default();
    assert_eq!(
        decide(&plain, &deploy(&["/home/u/site/index.html"])),
        Outcome::Allow
    );
    assert_eq!(
        evaluate(
            &plain,
            &deploy(&["/home/u/site/index.html", "/home/u/.bashrc"]),
            Utc::now()
        ),
        Decision::ask(AskReason::CodePath("/home/u/.bashrc".into()))
    );
}

#[test]
fn questions_from_several_parts_keep_every_reason() {
    let s = AgentSettings::default();
    let transfer = call(
        ToolName::Transfer,
        vec![
            remote_path(AgentMode::AutoEdits, ToolClass::Dangerous, "/srv/old"),
            local(LocalPathKind::Special, "//server/share/x"),
        ],
    );
    let Decision::Ask { grants, reasons } = evaluate(&s, &transfer, Utc::now()) else {
        panic!("both parts ask");
    };
    assert!(grants.is_empty());
    assert_eq!(
        reasons,
        [
            AskReason::Dangerous,
            AskReason::SensitivePath("//server/share/x".into())
        ]
    );
}
