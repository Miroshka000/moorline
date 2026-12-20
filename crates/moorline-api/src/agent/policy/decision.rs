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

impl Decision {
    /// The stricter of two decisions: a hidden host hides the whole call, then any deny, then ask.
    pub fn stricter(self, other: Decision) -> Decision {
        match (self, other) {
            (Decision::Ask { grantable: x }, Decision::Ask { grantable: y }) => {
                Decision::Ask { grantable: x && y }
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
