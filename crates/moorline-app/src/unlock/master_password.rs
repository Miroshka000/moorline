use rust_i18n::t;

/// Shortest master password accepted for a new vault or a password change.
pub const MIN_MASTER_CHARS: usize = 8;

/// Why a new master password is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MasterProblem {
    TooShort,
    Mismatch,
}

impl MasterProblem {
    /// What the unlock screen says about it.
    pub fn message(self) -> String {
        match self {
            Self::TooShort => t!("unlock.too_short", min = MIN_MASTER_CHARS),
            Self::Mismatch => t!("unlock.mismatch"),
        }
        .into_owned()
    }
}

/// A new master password: long enough and typed the same twice.
pub fn check_new_master(password: &str, repeated: &str) -> Result<(), MasterProblem> {
    if password.chars().count() < MIN_MASTER_CHARS {
        return Err(MasterProblem::TooShort);
    }
    if password != repeated {
        return Err(MasterProblem::Mismatch);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_master_must_be_long_and_repeated() {
        assert_eq!(
            check_new_master("short", "short"),
            Err(MasterProblem::TooShort)
        );
        assert_eq!(
            check_new_master("moorline", "moorlinx"),
            Err(MasterProblem::Mismatch)
        );
        assert_eq!(check_new_master("moorline", "moorline"), Ok(()));
        assert_eq!(
            check_new_master("пароль12", "пароль12"),
            Ok(()),
            "length counts characters, not bytes"
        );
    }
}
