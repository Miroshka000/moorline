//! What can be wrong with a profile file or one of its buttons.

use moorline_api::KError;

/// Why a profile file, or one button of it, was skipped.
#[derive(Debug, thiserror::Error)]
pub(super) enum ProfileError {
    #[error("cannot read: {0}")]
    Read(#[from] std::io::Error),
    #[error("file is larger than {limit} bytes")]
    TooLarge { limit: u64 },
    #[error(transparent)]
    Toml(#[from] toml::de::Error),
    #[error("profile has no name")]
    NoName,
    #[error("matcher needs `command` or `title`")]
    EmptyMatcher,
    #[error("`{field}` is not a valid regex: {source}")]
    Regex {
        field: &'static str,
        source: regex::Error,
    },
    #[error("button `{keys}`: {problem}")]
    Button {
        keys: String,
        problem: ButtonProblem,
    },
    #[error("profile `{0}` is defined twice")]
    Duplicate(String),
}

/// Why a button was left out of its profile.
#[derive(Debug, thiserror::Error)]
pub(super) enum ButtonProblem {
    #[error("empty label")]
    EmptyLabel,
    #[error("label has no `{0}` text")]
    NoFallbackLabel(&'static str),
    #[error(transparent)]
    Keys(#[from] KError),
}
