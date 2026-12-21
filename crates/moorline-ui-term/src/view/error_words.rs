//! Why a shell did not start, in the interface language.

use moorline_api::KError;
use rust_i18n::t;

/// One sentence for the bar under a terminal whose shell did not start. Messages from the core
/// never hold secrets (`KError` contract), so the detail is shown as is.
pub(super) fn start_error(error: &KError) -> String {
    let words = match error {
        KError::HostKeyRejected { .. } => t!("start.host_key_rejected"),
        KError::AuthFailed(detail) => t!("start.auth_failed", detail = detail),
        KError::Connection(detail) => t!("start.connection", detail = detail),
        KError::Disconnected => t!("start.disconnected"),
        KError::Timeout { secs } => t!("start.timeout", secs = secs),
        KError::Cancelled | KError::UserDenied => t!("start.cancelled"),
        KError::VaultLocked => t!("start.vault_locked"),
        KError::NotFound(what) => t!("start.not_found", what = what),
        KError::Io(detail) => t!("start.io", detail = detail),
        KError::Remote(_)
        | KError::Sftp(_)
        | KError::PolicyDenied(_)
        | KError::ApprovalTimeout { .. }
        | KError::Invalid(_)
        | KError::Conflict(_)
        | KError::Ambiguous { .. }
        | KError::Unsupported(_)
        | KError::Internal(_) => t!("start.other", detail = error),
    };
    words.into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sentence_keeps_the_detail_of_the_error() {
        let refused = start_error(&KError::Connection("refused".to_owned()));
        assert!(
            refused.contains("refused") && !refused.contains("start."),
            "{refused}"
        );
        let late = start_error(&KError::Timeout { secs: 15 });
        assert!(late.contains("15"), "{late}");
    }
}
