use super::Grant;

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
    /// Ask a human. `grants` are the exact allow rules that would let this call through next
    /// time; empty when Dangerous, a sensitive path or an ask rule forced the question.
    Ask {
        grants: Vec<Grant>,
    },
    Deny(DenyReason),
}

impl Decision {
    /// A question that no grant can answer in advance.
    pub fn ask_only() -> Self {
        Decision::Ask { grants: Vec::new() }
    }

    /// The UI may offer "for 10 minutes" and "always".
    pub fn grantable(&self) -> bool {
        matches!(self, Decision::Ask { grants } if !grants.is_empty())
    }

    /// The stricter of two decisions: a hidden host hides the whole call, then any deny, then
    /// ask. Two questions are grantable only together.
    pub fn stricter(self, other: Decision) -> Decision {
        match (self, other) {
            (Decision::Ask { grants: mut a }, Decision::Ask { grants: b }) => {
                if a.is_empty() || b.is_empty() {
                    return Decision::ask_only();
                }
                a.extend(b);
                Decision::Ask { grants: a }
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
