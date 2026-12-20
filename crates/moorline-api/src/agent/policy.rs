//! Who may do what. The user picks an [`AgentMode`] per host (modelled on Claude Code's
//! permission modes) and writes [`PermissionRule`]s; [`evaluate`] turns them into a
//! [`Decision`] for one call.
//!
//! `moorline-agent` describes every call as a [`PolicyCall`]: one [`CallPart`] per host or
//! local file it touches, each remote part with a [`ToolClass`]. Order of checks for a part:
//! 1. hidden host → deny (answered as `NotFound`);
//! 2. deny rules;
//! 3. read-only host and a non-Read class → deny;
//! 4. local parts: Moorline's own secrets → deny, sensitive paths → ask;
//! 5. ask rules;
//! 6. Dangerous → ask (in `Bypass` only if `dangerous_asks_in_bypass`);
//! 7. allow rules and grants;
//! 8. local parts: [`LocalAccessMode`];
//! 9. the mode's default.
//!
//! A call with several parts (both ends of a transfer) gets the strictest of their decisions.

use super::rules::{PermissionRule, RuleAction, RuleTarget};
use super::service::ToolName;
use crate::ids::{GroupId, HostId};
use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// What AI agents may do on one host. Set by the user per host; agents can never change it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AgentMode {
    /// Agents cannot see the host: every call answers `NotFound`.
    Hidden,
    /// Read tools only.
    #[default]
    ReadOnly,
    /// Read tools run; everything else asks a human.
    Ask,
    /// Read and Write tools run; free-form `exec` and Dangerous calls ask.
    AutoEdits,
    /// Everything runs without asking, except ask rules and, by default, Dangerous calls.
    Bypass,
}

/// How agents may touch files on this machine (the user's PC). One global setting.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LocalAccessMode {
    /// Every local read or write asks a human.
    #[default]
    Ask,
    /// Local reads and writes run without asking; sensitive paths still ask.
    Auto,
}

/// How much a remote action can change. Assigned per call by `moorline-agent` (ARCHITECTURE §5).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ToolClass {
    /// No side effects. Includes `exec` of a command from the built-in read-only allowlist.
    Read,
    /// A targeted change through a structured tool: write a file, restart a service, pull an image.
    Write,
    /// A free-form command: `exec` that is neither read-only nor dangerous.
    Exec,
    /// Destructive or wide-impact: recursive remove, stop/disable, docker rm/prune,
    /// `compose down`, `-R` forwards, non-loopback binds, `sudo`, commands matching danger patterns.
    Dangerous,
}

/// Where a local path falls, decided by `moorline-agent` after canonicalizing it
/// (symlinks, junctions, case on Windows).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LocalPathKind {
    Regular,
    /// On the built-in or user sensitive list, or a UNC/device path, or an alternate data stream.
    Sensitive,
    /// Moorline's own secrets (vault database, bridge token): never readable or writable by agents.
    MoorlineSecret,
}

/// The facts about a host the policy needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostFacts {
    pub id: HostId,
    pub mode: AgentMode,
    /// The host's group and all its ancestors.
    pub groups: Vec<GroupId>,
    pub tags: Vec<String>,
}

/// One thing a tool call touches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallPart {
    /// An action on a saved host. `subject` is what rules match: the command for `exec`, the
    /// normalized path for `fs_*` and `transfer`, the unit, container or image for the others.
    Remote {
        host: HostFacts,
        class: ToolClass,
        subject: String,
    },
    /// A file on this machine that the call reads (`write == false`) or writes. `path` is
    /// canonical, with `/` separators.
    Local {
        path: String,
        kind: LocalPathKind,
        write: bool,
    },
}

/// A tool call as the policy sees it. A call without parts (a listing) is allowed; its
/// implementation must still drop hidden hosts from the result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyCall {
    pub tool: ToolName,
    /// MCP client name from the bridge handshake.
    pub client: String,
    pub parts: Vec<CallPart>,
}

/// Default for [`AgentSettings::approval_timeout_secs`]: below the ~60 s request timeout of MCP clients.
pub const DEFAULT_APPROVAL_TIMEOUT_SECS: u32 = 45;

/// The user's agent permissions. Stored encrypted in the vault, never in `settings.toml`, so
/// neither an agent nor a stray process can rewrite them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct AgentSettings {
    /// Mode given to hosts created from now on.
    pub default_mode: AgentMode,
    pub local_access: LocalAccessMode,
    /// Checked deny → ask → allow; within each action the first match wins.
    pub rules: Vec<PermissionRule>,
    /// Extra sensitive local path globs, on top of the built-in list in `moorline-agent`.
    pub sensitive_paths: Vec<String>,
    /// Ask for Dangerous calls even in `Bypass` mode.
    pub dangerous_asks_in_bypass: bool,
    /// How long a call waits for a human before failing with `KError::ApprovalTimeout`.
    pub approval_timeout_secs: u32,
    /// Also confirm forwarded-agent signatures on hosts where agents cannot run commands
    /// (where they can, signatures are always confirmed).
    pub confirm_all_agent_signatures: bool,
}

impl Default for AgentSettings {
    fn default() -> Self {
        Self {
            default_mode: AgentMode::default(),
            local_access: LocalAccessMode::default(),
            rules: Vec::new(),
            sensitive_paths: Vec::new(),
            dangerous_asks_in_bypass: true,
            approval_timeout_secs: DEFAULT_APPROVAL_TIMEOUT_SECS,
            confirm_all_agent_signatures: true,
        }
    }
}

/// Why a call was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DenyReason {
    /// The host is hidden: answer exactly as if it did not exist (`KError::NotFound`).
    HostHidden,
    /// A deny rule matched; carries the rule as written, e.g. `exec(rm *)`.
    Rule(String),
    /// The host is read-only for agents and the call changes something.
    ReadOnly,
    /// The call touches Moorline's own secrets.
    MoorlineSecret,
}

/// What to do with a call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Allow,
    /// Ask a human. `grantable`: an allow grant ("for 10 minutes", "always") would decide this
    /// call next time. False when Dangerous, a sensitive path or an ask rule forced the question.
    Ask {
        grantable: bool,
    },
    Deny(DenyReason),
}

/// Decide one call. Pure: same settings, call and time give the same answer.
pub fn evaluate(settings: &AgentSettings, call: &PolicyCall, now: DateTime<Utc>) -> Decision {
    call.parts
        .iter()
        .map(|part| evaluate_part(settings, call, part, now))
        .fold(Decision::Allow, stricter)
}

fn evaluate_part(
    settings: &AgentSettings,
    call: &PolicyCall,
    part: &CallPart,
    now: DateTime<Utc>,
) -> Decision {
    match part {
        CallPart::Remote {
            host,
            class,
            subject,
        } => evaluate_remote(settings, call, host, *class, subject, now),
        CallPart::Local { path, kind, .. } => evaluate_local(settings, call, path, *kind, now),
    }
}

fn evaluate_remote(
    settings: &AgentSettings,
    call: &PolicyCall,
    host: &HostFacts,
    class: ToolClass,
    subject: &str,
    now: DateTime<Utc>,
) -> Decision {
    if host.mode == AgentMode::Hidden {
        return Decision::Deny(DenyReason::HostHidden);
    }
    let target = RuleTarget::Host(host);
    let rule = |action| first_rule(settings, call, target, subject, action, now);
    if let Some(deny) = rule(RuleAction::Deny) {
        return Decision::Deny(DenyReason::Rule(deny.to_string()));
    }
    if host.mode == AgentMode::ReadOnly && class != ToolClass::Read {
        return Decision::Deny(DenyReason::ReadOnly);
    }
    if rule(RuleAction::Ask).is_some() {
        return Decision::Ask { grantable: false };
    }
    let bypass_skips_danger = host.mode == AgentMode::Bypass && !settings.dangerous_asks_in_bypass;
    if class == ToolClass::Dangerous && !bypass_skips_danger {
        return Decision::Ask { grantable: false };
    }
    if rule(RuleAction::Allow).is_some() {
        return Decision::Allow;
    }
    mode_default(host.mode, class)
}

fn evaluate_local(
    settings: &AgentSettings,
    call: &PolicyCall,
    path: &str,
    kind: LocalPathKind,
    now: DateTime<Utc>,
) -> Decision {
    let rule = |action| first_rule(settings, call, RuleTarget::Local, path, action, now);
    if let Some(deny) = rule(RuleAction::Deny) {
        return Decision::Deny(DenyReason::Rule(deny.to_string()));
    }
    match kind {
        LocalPathKind::MoorlineSecret => return Decision::Deny(DenyReason::MoorlineSecret),
        LocalPathKind::Sensitive => return Decision::Ask { grantable: false },
        LocalPathKind::Regular => {}
    }
    if rule(RuleAction::Ask).is_some() {
        return Decision::Ask { grantable: false };
    }
    if rule(RuleAction::Allow).is_some() {
        return Decision::Allow;
    }
    match settings.local_access {
        LocalAccessMode::Ask => Decision::Ask { grantable: true },
        LocalAccessMode::Auto => Decision::Allow,
    }
}

fn mode_default(mode: AgentMode, class: ToolClass) -> Decision {
    match (mode, class) {
        (AgentMode::Hidden, _) => Decision::Deny(DenyReason::HostHidden),
        (_, ToolClass::Read) | (AgentMode::Bypass, _) => Decision::Allow,
        (AgentMode::ReadOnly, _) => Decision::Deny(DenyReason::ReadOnly),
        (_, ToolClass::Dangerous) => Decision::Ask { grantable: false },
        (AgentMode::AutoEdits, ToolClass::Write) => Decision::Allow,
        (AgentMode::Ask | AgentMode::AutoEdits, _) => Decision::Ask { grantable: true },
    }
}

fn first_rule<'s>(
    settings: &'s AgentSettings,
    call: &PolicyCall,
    target: RuleTarget<'_>,
    subject: &str,
    action: RuleAction,
    now: DateTime<Utc>,
) -> Option<&'s PermissionRule> {
    settings.rules.iter().find(|rule| {
        rule.action == action
            && rule.applies(call.tool, &call.client, target, now)
            && rule.matches_subject(target, subject)
    })
}

/// The stricter of two decisions: a hidden host hides the whole call, then any deny, then ask.
fn stricter(a: Decision, b: Decision) -> Decision {
    fn rank(decision: &Decision) -> u8 {
        match decision {
            Decision::Allow => 0,
            Decision::Ask { .. } => 1,
            Decision::Deny(DenyReason::HostHidden) => 3,
            Decision::Deny(_) => 2,
        }
    }
    match (a, b) {
        (Decision::Ask { grantable: x }, Decision::Ask { grantable: y }) => {
            Decision::Ask { grantable: x && y }
        }
        (a, b) if rank(&b) > rank(&a) => b,
        (a, _) => a,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::RuleScope;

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

    #[test]
    fn settings_deserialize_from_partial_json() {
        let s: AgentSettings = serde_json::from_str(r#"{"default_mode":"ask"}"#).unwrap();
        assert_eq!(s.default_mode, AgentMode::Ask);
        assert!(s.dangerous_asks_in_bypass);
        assert_eq!(s.approval_timeout_secs, DEFAULT_APPROVAL_TIMEOUT_SECS);
    }
}
