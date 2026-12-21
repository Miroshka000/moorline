//! The journal in the interface language. Records are stored in one fixed form; the user's own
//! changes to the agents' permissions are put into the words of the settings.

use crate::agent_modes::{
    AGENT_SETTINGS_TOOL, HOST_MODE_TOOL, PASSWORD_COPIED_TOOL, PASSWORD_SHOWN_TOOL, USER_CLIENT,
    mode_label,
};
use crate::approvals::escape_hidden;
use crate::settings_ui::{local_access_from_key, local_access_label, mode_from_key};
use moorline_api::KResult;
use moorline_api::model::{AuditOutcome, NewAuditEntry};
use moorline_api::store::AuditVerification;
use rust_i18n::t;

/// Between the old and the new value of a change.
const CHANGE: &str = " -> ";

/// What a record says was done.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct ActionWords {
    /// The tool, or what was changed.
    pub what: String,
    /// Its arguments, or the change.
    pub details: String,
    /// The details are what went to a server, not words.
    pub verbatim: bool,
}

/// "You" for changes made at this keyboard, the client's own name otherwise.
pub(super) fn client_name(client: &str) -> String {
    if client == USER_CLIENT {
        t!("audit.you").into_owned()
    } else {
        escape_hidden(client)
    }
}

/// The tool and arguments of an agent's call, or the user's change in words.
pub(super) fn action_words(record: &NewAuditEntry) -> ActionWords {
    let summary = record.args_summary.as_str();
    let words = match record.tool.as_str() {
        // `web-1: ask -> bypass`: the host has a column of its own.
        HOST_MODE_TOOL => summary.rsplit_once(": ").map(|(_, change)| ActionWords {
            what: t!("audit.host_mode").into_owned(),
            details: change_words(change),
            verbatim: false,
        }),
        AGENT_SETTINGS_TOOL => settings_change(summary),
        PASSWORD_SHOWN_TOOL => Some(password_words(t!("audit.password_shown"), summary)),
        PASSWORD_COPIED_TOOL => Some(password_words(t!("audit.password_copied"), summary)),
        _ => None,
    };
    words.unwrap_or_else(|| ActionWords {
        what: escape_hidden(&record.tool),
        details: escape_hidden(summary),
        verbatim: true,
    })
}

/// "Password shown", and whose.
fn password_words(what: std::borrow::Cow<'_, str>, label: &str) -> ActionWords {
    ActionWords {
        what: what.into_owned(),
        details: escape_hidden(label),
        verbatim: false,
    }
}

/// `default_mode: ask -> bypass`, `add rule: deny exec(rm *)`.
fn settings_change(summary: &str) -> Option<ActionWords> {
    let (name, details) = summary.split_once(": ")?;
    let (what, verbatim) = match name {
        "default_mode" => (t!("settings.default_mode"), false),
        "local_access" => (t!("settings.local_access"), false),
        "dangerous_asks_in_bypass" => (t!("settings.dangerous_in_bypass"), false),
        "confirm_all_agent_signatures" => (t!("settings.confirm_signatures"), false),
        "approval_timeout_secs" => (t!("settings.approval_timeout"), false),
        "add rule" => (t!("audit.rule_added"), true),
        "remove rule" => (t!("audit.rule_removed"), true),
        "add sensitive path" => (t!("audit.path_added"), true),
        "remove sensitive path" => (t!("audit.path_removed"), true),
        _ => return None,
    };
    let details = if verbatim {
        escape_hidden(details)
    } else {
        change_words(details)
    };
    Some(ActionWords {
        what: what.into_owned(),
        details,
        verbatim,
    })
}

/// `ask -> bypass` as "Ask → No questions".
fn change_words(change: &str) -> String {
    let words: Vec<String> = change.split(CHANGE).map(value_words).collect();
    words.join(" → ")
}

fn value_words(value: &str) -> String {
    if let Some(mode) = mode_from_key(value) {
        return mode_label(mode);
    }
    if let Some(access) = local_access_from_key(value) {
        return local_access_label(access);
    }
    match value {
        "true" => t!("audit.on").into_owned(),
        "false" => t!("audit.off").into_owned(),
        other => escape_hidden(other),
    }
}

/// How a call ended, in the UI's words.
pub(super) fn outcome_text(outcome: &AuditOutcome) -> String {
    match outcome {
        AuditOutcome::Ok => t!("audit.ok"),
        AuditOutcome::Error { .. } => t!("audit.error"),
        AuditOutcome::DeniedByPolicy => t!("audit.denied_by_policy"),
        AuditOutcome::DeniedByUser => t!("audit.denied_by_user"),
        AuditOutcome::ApprovedByUser => t!("audit.approved"),
        AuditOutcome::ApprovalTimedOut => t!("audit.timed_out"),
        AuditOutcome::Cancelled => t!("audit.cancelled"),
    }
    .into_owned()
}

/// The result of the chain check, in the UI's words.
pub(super) fn verification_text(result: KResult<AuditVerification>) -> String {
    match result {
        Ok(AuditVerification::Intact { entries }) => t!("audit.intact", entries = entries),
        Ok(AuditVerification::BrokenAt { seq }) => t!("audit.broken", seq = seq),
        Ok(AuditVerification::Truncated {
            expected_last_seq,
            found_last_seq,
        }) => t!(
            "audit.truncated",
            expected = expected_last_seq,
            found = found_last_seq
        ),
        Err(error) => t!("audit.verify_failed", error = error),
    }
    .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn record(tool: &str, summary: &str) -> NewAuditEntry {
        NewAuditEntry {
            at: Utc::now(),
            client: USER_CLIENT.to_owned(),
            tool: tool.to_owned(),
            hosts: Vec::new(),
            args_summary: summary.to_owned(),
            outcome: AuditOutcome::Ok,
        }
    }

    fn details(tool: &str, summary: &str) -> (String, bool) {
        let words = action_words(&record(tool, summary));
        (words.details, words.verbatim)
    }

    #[test]
    fn the_users_changes_are_told_in_the_words_of_the_settings() {
        rust_i18n::set_locale("en");
        let mode = details(HOST_MODE_TOOL, "db: 1: auto_edits -> bypass");
        assert_eq!(mode, ("Auto edits → No questions".to_owned(), false));
        let flag = details(
            AGENT_SETTINGS_TOOL,
            "dangerous_asks_in_bypass: true -> false",
        );
        assert_eq!(flag, ("on → off".to_owned(), false));
        let seconds = details(AGENT_SETTINGS_TOOL, "approval_timeout_secs: 60 -> 90");
        assert_eq!(seconds, ("60 → 90".to_owned(), false));
    }

    #[test]
    fn rules_paths_and_commands_stay_as_written() {
        let rule = details(AGENT_SETTINGS_TOOL, "add rule: deny exec(rm -rf: *)");
        assert_eq!(rule, ("deny exec(rm -rf: *)".to_owned(), true));
        let command = action_words(&record("exec", "echo a -> b"));
        assert_eq!(command.what, "exec");
        assert_eq!(
            (command.details.as_str(), command.verbatim),
            ("echo a -> b", true)
        );
    }

    #[test]
    fn a_change_of_an_unknown_kind_is_shown_as_it_was_recorded() {
        let words = action_words(&record(AGENT_SETTINGS_TOOL, "something new"));
        assert_eq!(words.what, AGENT_SETTINGS_TOOL);
        assert_eq!(words.details, "something new");
    }
}
