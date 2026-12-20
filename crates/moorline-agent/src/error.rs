//! The agent's own errors: what went wrong inside a tool. At the tool's boundary each becomes
//! the `moorline_api::KError` the model and the audit log get; refusals of the policy (denied,
//! timed out, cancelled) are `KError`s from the start, the gate is that boundary.

use crate::output::REDACTED;
use moorline_api::KError;
use moorline_api::error::Candidate;

#[derive(Debug, thiserror::Error)]
pub enum AgentError {
    #[error("local path `{0}` must be absolute")]
    RelativeLocalPath(String),
    #[error("local path is empty or holds NUL")]
    EmptyLocalPath,
    #[error("local path is not valid UTF-8")]
    LocalPathNotUtf8,
    #[error("there is no home folder to expand `~`")]
    NoHomeFolder,
    #[error("{folder} holds more than {limit} files and folders: work on smaller parts")]
    TooManyEntries { folder: String, limit: usize },
    #[error("command must hold 1 to {0} bytes")]
    CommandSize(usize),
    #[error(
        "stdin holds {len} bytes, at most {max} are taken: write bigger input to a file with \
         fs_write or transfer and let the command read it"
    )]
    StdinTooLong { len: usize, max: usize },
    #[error("{0} is a folder: use fs_list")]
    ReadFolder(String),
    #[error("{0} is a folder, not a log file")]
    LogFolder(String),
    #[error("line {0} is too far into the file: page there with next_cursor")]
    LineTooFar(u64),
    #[error("cursor `{0}` is not a next_cursor")]
    BadCursor(String),
    #[error("content is not base64: {0}")]
    NotBase64(String),
    #[error(
        "content holds {} from a redacted read: write the real values or leave those lines out",
        REDACTED
    )]
    RedactedContent,
    #[error("content is over {0} bytes")]
    ContentTooLarge(u64),
    #[error("{0} jobs are running: wait for them or cancel some")]
    TooManyJobs(usize),
    #[error("{0} is not installed on the host")]
    NotInstalled(String),
    /// A command that must succeed did not; `message` is already redacted.
    #[error("{what} failed ({code}): {message}")]
    CommandFailed {
        what: String,
        code: String,
        message: String,
    },
    /// A host, job, transfer, forward or unit that does not exist for this agent.
    #[error("not found: {0}")]
    NotFound(String),
    #[error("{what} names more than one host")]
    AmbiguousHost {
        what: String,
        candidates: Vec<Candidate>,
    },
}

impl From<AgentError> for KError {
    fn from(error: AgentError) -> Self {
        match error {
            AgentError::NotFound(what) => KError::NotFound(what),
            AgentError::AmbiguousHost { what, candidates } => {
                KError::Ambiguous { what, candidates }
            }
            AgentError::NotInstalled(_) => KError::Unsupported(error.to_string()),
            AgentError::CommandFailed { .. } => KError::Remote(error.to_string()),
            other => KError::Invalid(other.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_error_becomes_the_kind_the_model_expects() {
        let missing = KError::from(AgentError::NotFound("job 1".into()));
        assert!(matches!(missing, KError::NotFound(what) if what == "job 1"));
        let tool = KError::from(AgentError::NotInstalled("docker".into()));
        assert!(matches!(tool, KError::Unsupported(text) if text.contains("docker")));
        let input = KError::from(AgentError::BadCursor("x".into()));
        assert!(matches!(input, KError::Invalid(text) if text.contains("`x`")));
        let marker = AgentError::RedactedContent.to_string();
        assert!(marker.contains(REDACTED), "{marker}");
    }
}
