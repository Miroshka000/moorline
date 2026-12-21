use super::mode_key;
use chrono::Utc;
use moorline_api::KResult;
use moorline_api::agent::AgentMode;
use moorline_api::core::Core;
use moorline_api::ids::HostId;
use moorline_api::model::{AuditOutcome, NewAuditEntry};
use moorline_api::store::AgentSettingsChange;

/// Who made a permission change in the audit log: the person at the keyboard.
pub const USER_CLIENT: &str = "user";
/// Audit tool name of a host's agent mode change.
pub const HOST_MODE_TOOL: &str = "host_mode";
/// Audit tool name of a change to the agent settings (default mode, rules, paths…).
pub const AGENT_SETTINGS_TOOL: &str = "agent_settings";
/// Audit tool names of a look at a saved password and of a copy of it.
pub const PASSWORD_SHOWN_TOOL: &str = "password_shown";
pub const PASSWORD_COPIED_TOOL: &str = "password_copied";

/// Sets a host's agent mode and records the change. Callers confirm "no questions" first.
pub async fn set_host_mode(core: &Core, host: HostId, mode: AgentMode) -> KResult<()> {
    let mut stored = core.hosts.host(host).await?;
    if stored.agent_mode == mode {
        return Ok(());
    }
    let summary = format!(
        "{}: {} -> {}",
        stored.label,
        mode_key(stored.agent_mode),
        mode_key(mode)
    );
    stored.agent_mode = mode;
    stored.updated_at = Utc::now();
    core.hosts.upsert_host(stored).await?;
    core.audit
        .append(user_change(HOST_MODE_TOOL, vec![host], summary))
        .await
        .map(drop)
}

/// Applies `change` to the stored agent settings in one transaction and records what changed in
/// one line: an agent's "always" grant saved meanwhile is kept, not overwritten.
pub async fn save_agent_settings(
    core: &Core,
    change: AgentSettingsChange,
    what: String,
) -> KResult<()> {
    core.hosts.update_agent_settings(change).await?;
    core.audit
        .append(user_change(AGENT_SETTINGS_TOOL, Vec::new(), what))
        .await
        .map(drop)
}

/// Records that the user looked at (or copied, by `tool`) the password of the identity called
/// `label`. The password itself is nowhere near this.
pub async fn record_use_of_password(core: &Core, tool: &str, label: String) -> KResult<()> {
    core.audit
        .append(user_change(tool, Vec::new(), label))
        .await
        .map(drop)
}

fn user_change(tool: &str, hosts: Vec<HostId>, summary: String) -> NewAuditEntry {
    NewAuditEntry {
        at: Utc::now(),
        client: USER_CLIENT.to_owned(),
        tool: tool.to_owned(),
        hosts,
        args_summary: summary,
        outcome: AuditOutcome::Ok,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_testkit::fake_core;
    use moorline_testkit::fixtures::ids::WEB_2;

    #[tokio::test]
    async fn a_mode_change_is_saved_and_audited_as_the_users() {
        let core = fake_core();
        set_host_mode(&core, WEB_2, AgentMode::Bypass)
            .await
            .expect("the mode is saved");
        let host = core.hosts.host(WEB_2).await.ok();
        assert_eq!(host.map(|h| h.agent_mode), Some(AgentMode::Bypass));
        let last = core
            .audit
            .tail(1, None)
            .await
            .ok()
            .and_then(|mut t| t.pop());
        let last = last.map(|entry| entry.record);
        assert_eq!(last.as_ref().map(|r| r.client.as_str()), Some(USER_CLIENT));
        assert_eq!(last.as_ref().map(|r| r.tool.as_str()), Some(HOST_MODE_TOOL));
        assert_eq!(
            last.map(|r| r.args_summary),
            Some("web-2: ask -> bypass".to_owned())
        );
    }

    #[tokio::test]
    async fn a_settings_change_keeps_what_was_stored_meanwhile() {
        let core = fake_core();
        let mut stored = core.hosts.agent_settings().await.expect("settings read");
        stored.sensitive_paths.push("~/.granted".to_owned());
        core.hosts
            .set_agent_settings(stored)
            .await
            .expect("settings saved");
        save_agent_settings(
            &core,
            Box::new(|s| s.dangerous_asks_in_bypass = !s.dangerous_asks_in_bypass),
            "dangerous asks".to_owned(),
        )
        .await
        .expect("the change is saved");
        let after = core.hosts.agent_settings().await.expect("settings read");
        assert!(after.sensitive_paths.iter().any(|p| p == "~/.granted"));
        let last = core
            .audit
            .tail(1, None)
            .await
            .ok()
            .and_then(|mut t| t.pop());
        assert_eq!(
            last.map(|entry| entry.record.tool),
            Some(AGENT_SETTINGS_TOOL.to_owned())
        );
    }

    #[tokio::test]
    async fn a_look_at_a_password_is_recorded_by_name() {
        let core = fake_core();
        record_use_of_password(&core, PASSWORD_SHOWN_TOOL, "db admin".to_owned())
            .await
            .expect("it is recorded");
        let last = core.audit.tail(1, None).await.expect("the log reads");
        let record = &last[0].record;
        assert_eq!(record.client, USER_CLIENT);
        assert_eq!(record.tool, PASSWORD_SHOWN_TOOL);
        assert_eq!(record.args_summary, "db admin");
    }

    #[tokio::test]
    async fn setting_the_same_mode_writes_nothing() {
        let core = fake_core();
        let entries = |tail: KResult<Vec<moorline_api::model::AuditEntry>>| {
            tail.expect("the audit log reads").len()
        };
        let before = entries(core.audit.tail(100, None).await);
        set_host_mode(&core, WEB_2, AgentMode::Ask)
            .await
            .expect("an unchanged mode is not an error");
        assert_eq!(entries(core.audit.tail(100, None).await), before);
    }
}
