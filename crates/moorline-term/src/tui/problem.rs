use std::fmt;
use std::path::{Path, PathBuf};

/// Something wrong with a profile file; the file or the button was skipped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileProblem {
    /// The profile file, or the folder when it could not be listed.
    pub file: PathBuf,
    /// What is wrong, for the settings screen.
    pub message: String,
}

impl ProfileProblem {
    pub(super) fn new(file: &Path, problem: impl fmt::Display) -> Self {
        Self {
            file: file.to_path_buf(),
            message: problem.to_string(),
        }
    }
}

impl fmt::Display for ProfileProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.file.display(), self.message)
    }
}
