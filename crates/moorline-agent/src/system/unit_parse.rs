//! `systemctl show` output: `Key=value` lines.

use crate::error::AgentError;
use moorline_api::KResult;
use moorline_api::agent::ServiceStatus;

/// The properties `service_status` asks `systemctl show` for.
pub const UNIT_PROPERTIES: &str =
    "--property=Id,LoadState,ActiveState,SubState,UnitFileState,MainPID,ActiveEnterTimestamp";

/// The status of `unit` from `systemctl show`; a unit systemd does not know is `NotFound`.
pub fn parse_show(output: &str, unit: &str) -> KResult<ServiceStatus> {
    let value = |key: &str| {
        output
            .lines()
            .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
            .map(str::trim)
            .unwrap_or_default()
    };
    if value("LoadState") == "not-found" || value("ActiveState").is_empty() {
        return Err(AgentError::NotFound(format!("unit {unit}")).into());
    }
    let id = value("Id");
    Ok(ServiceStatus {
        unit: if id.is_empty() { unit } else { id }.to_owned(),
        active: value("ActiveState").to_owned(),
        sub: value("SubState").to_owned(),
        enabled: value("UnitFileState").to_owned(),
        since: Some(value("ActiveEnterTimestamp"))
            .filter(|s| !s.is_empty() && *s != "n/a")
            .map(str::to_owned),
        main_pid: value("MainPID").parse().ok().filter(|pid| *pid > 0),
        recent_log: String::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::KError;

    #[test]
    fn show_output_becomes_a_status() {
        let output = "Id=nginx.service\nLoadState=loaded\nActiveState=active\nSubState=running\n\
                      UnitFileState=enabled\nMainPID=101\n\
                      ActiveEnterTimestamp=Sun 2026-12-20 10:00:00 UTC\n";
        let status = parse_show(output, "nginx").unwrap();
        assert_eq!(status.unit, "nginx.service");
        assert_eq!(
            (status.active.as_str(), status.sub.as_str()),
            ("active", "running")
        );
        assert_eq!(status.main_pid, Some(101));
        assert_eq!(status.since.as_deref(), Some("Sun 2026-12-20 10:00:00 UTC"));
        let stopped = "Id=app.service\nLoadState=loaded\nActiveState=inactive\nSubState=dead\n\
                       UnitFileState=disabled\nMainPID=0\nActiveEnterTimestamp=\n";
        let stopped = parse_show(stopped, "app.service").unwrap();
        assert_eq!((stopped.main_pid, stopped.since), (None, None));
    }

    #[test]
    fn an_unknown_unit_is_not_found() {
        let output = "Id=nope.service\nLoadState=not-found\nActiveState=inactive\n";
        assert!(matches!(
            parse_show(output, "nope"),
            Err(KError::NotFound(_))
        ));
    }
}
