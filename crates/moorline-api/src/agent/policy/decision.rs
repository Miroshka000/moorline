use super::Grant;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Why a call was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DenyReason {
    /// The host is hidden: answer exactly as if it did not exist (`KError::NotFound`).
    HostHidden,
    /// A deny rule matched; carries the rule as written, e.g. `exec(rm *)`.
    Rule(String),
    /// The host is read-only for agents and the call changes something.
    ReadOnly,
    /// The call touches Moorline's own files (`LocalPathKind::Moorline`, `MOORLINE_SECRET_PATHS`).
    MoorlineFiles,
}

/// Why a call asks beyond what its mode asks for; the approval bar shows each.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum AskReason {
    /// A Dangerous action.
    Dangerous,
    /// An ask rule, as written.
    Rule(String),
    /// A sensitive or special file on this machine, also one inside a copied folder.
    SensitivePath(String),
    /// A remote path where a change runs code or decides who can log in.
    CodePath(String),
}

/// What to do with a call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Allow,
    /// Ask a human. `grants` are the exact allow rules that would let this call through next
    /// time; empty when none could (Dangerous, a sensitive path, an ask rule, something inside a
    /// copied folder). `reasons` is empty when only the mode asks.
    Ask {
        grants: Vec<Grant>,
        reasons: Vec<AskReason>,
    },
    Deny(DenyReason),
}

impl Decision {
    /// A question that no grant can answer in advance.
    pub fn ask(reason: AskReason) -> Self {
        Decision::Ask {
            grants: Vec::new(),
            reasons: vec![reason],
        }
    }

    /// The UI may offer "for 10 minutes" and "always".
    pub fn grantable(&self) -> bool {
        matches!(self, Decision::Ask { grants, .. } if !grants.is_empty())
    }

    /// The stricter of two decisions: a hidden host hides the whole call, then any deny, then
    /// ask. Two questions keep all reasons and are grantable only together.
    pub fn stricter(self, other: Decision) -> Decision {
        match (self, other) {
            (
                Decision::Ask {
                    mut grants,
                    mut reasons,
                },
                Decision::Ask {
                    grants: other_grants,
                    reasons: other_reasons,
                },
            ) => {
                if grants.is_empty() || other_grants.is_empty() {
                    grants.clear();
                } else {
                    grants.extend(other_grants);
                }
                reasons.extend(other_reasons);
                Decision::Ask { grants, reasons }
            }
            (a, b) if b.rank() > a.rank() => b,
            (a, _) => a,
        }
    }

    fn rank(&self) -> u8 {
        match self {
            Decision::Allow => 0,
            Decision::Ask { .. } => 1,
            Decision::Deny(DenyReason::HostHidden) => 3,
            Decision::Deny(_) => 2,
        }
    }
}
