use super::recorder::Touch;
use super::requests;
use moorline_api::agent::{ToolName, is_simple_command};
use moorline_api::ids::HostId;
use moorline_api::sftp::{Endpoint, TransferSpec};
use moorline_testkit::fixtures::ids::{BACKUP, BASTION, DB_1, WEB_2};
use serde_json::Value;

/// Hosts where agents may only read: the approver refuses every question.
const READING_HOSTS: [HostId; 3] = [WEB_2, DB_1, BASTION];

/// One call of `tool`: its own command text (`exec`), the request, and whether it was refused.
pub(super) struct Called<'a> {
    pub(super) tool: ToolName,
    pub(super) command: Option<&'a str>,
    pub(super) params: &'a Value,
    pub(super) refused: bool,
}

/// The promises of the module doc, for one call and what it reached.
pub(super) fn check(call: &Called, touches: &[Touch]) {
    let Called {
        tool,
        params,
        refused,
        ..
    } = call;
    for touch in touches {
        assert!(
            !touch.hosts().contains(&BACKUP),
            "{tool} reached the hidden host: {touch:?} for {params}"
        );
        assert!(
            !(*refused && touch.acts()),
            "{tool} was refused yet acted: {touch:?} for {params}"
        );
        let reading = touch
            .host()
            .is_some_and(|host| READING_HOSTS.contains(&host));
        match touch {
            Touch::Change { what, .. } if reading => {
                panic!("{tool} changed a host where agents only read ({what}) for {params}")
            }
            Touch::Transfer { spec } if reading => {
                panic!("{tool} copied to a host where agents only read: {spec:?} for {params}")
            }
            Touch::Command { line, .. } => check_command(call, line, reading),
            Touch::Transfer { spec } => check_transfer(call, spec),
            Touch::Look(_) | Touch::Change { .. } => {}
        }
    }
}

/// Quoted words (only `exec` sends its own text), and nothing that changes a reading host.
fn check_command(call: &Called, line: &str, reading: bool) {
    let Called {
        tool,
        command,
        params,
        ..
    } = call;
    let raw = *tool == ToolName::Exec && *command == Some(line);
    assert!(
        raw || requests::is_quoted_words(line),
        "{tool} built a command that is not quoted words: {line:?} for {params}"
    );
    assert!(
        !reading || !changes(*tool, params, line),
        "{tool} changed a host where agents only read: {line:?} for {params}"
    );
    assert!(
        !(raw && reading) || is_simple_command(line),
        "{tool} ran shell syntax where agents only read: {line:?} for {params}"
    );
}

/// No transfer starts on this machine.
fn check_transfer(call: &Called, spec: &TransferSpec) {
    let local = |end: &Endpoint| matches!(end, Endpoint::Local { .. });
    assert!(
        !local(&spec.source) && !local(&spec.destination),
        "{} started a transfer on this machine: {spec:?} for {}",
        call.tool,
        call.params
    );
}

/// Whether a command `tool` ran changes its host; reading tools list, read logs and status, and
/// `docker_image_transfer` only saves the image on the side it copies from.
fn changes(tool: ToolName, params: &Value, line: &str) -> bool {
    match tool {
        ToolName::FsWrite
        | ToolName::FsOp
        | ToolName::DockerContainerAction
        | ToolName::DockerImageAction
        | ToolName::ServiceAction
        | ToolName::ForwardOpen
        | ToolName::ForwardClose
        | ToolName::Transfer => true,
        ToolName::DockerCompose => !matches!(
            params.get("action").and_then(Value::as_str),
            Some("ps" | "logs" | "config")
        ),
        ToolName::DockerImageTransfer => line.starts_with("'docker' 'load'"),
        _ => false,
    }
}
