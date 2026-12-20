use std::fmt;
use std::path::{Path, PathBuf};

/// Something wrong with a profile file; the file or the button was skipped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileProblem {
    pub file: PathBuf,
    pub message: String,
}

impl ProfileProblem {
    pub(super) fn new(file: &Path, message: String) -> Self {
        Self {
            file: file.to_path_buf(),
            message,
        }
    }
}

impl fmt::Display for ProfileProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.file.display(), self.message)
    }
}
