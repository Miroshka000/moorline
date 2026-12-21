//! The bridge socket's folder is Moorline's on Linux wherever it lies (docs/security/findings.md,
//! I5-07): without `XDG_RUNTIME_DIR` the app puts it in `<tmp>/moorline-<uid>/` (moorline-mcp),
//! and an agent that may download there could replace the socket. A download into that folder
//! must be denied without a question, as for the other folders of Moorline.
#![cfg(target_os = "linux")]

mod security_support;

use moorline_api::KError;
use moorline_api::agent::ToolName;
use moorline_api::ipc::SOCKET_FILE_NAME;
use moorline_api::paths::APP_DIR_NAME;
use moorline_testkit::ScriptedApprover;
use security_support::Rig;
use serde_json::json;
use std::os::unix::fs::MetadataExt;

#[tokio::test]
#[should_panic(expected = "open finding I5-07")]
async fn the_fallback_socket_folder_is_moorlines() {
    let rig = Rig::new(ScriptedApprover::denying());
    let uid = std::fs::metadata(rig.dirs.path())
        .expect("the rig's folder")
        .uid();
    let socket = std::env::temp_dir()
        .join(format!("{APP_DIR_NAME}-{uid}"))
        .join(SOCKET_FILE_NAME);
    let download = json!({
        "source": {"type": "remote", "host": "staging", "path": "/etc/hostname"},
        "destination": {"type": "local", "path": socket.to_str().expect("a UTF-8 path")}
    });
    let result = rig.call(ToolName::Transfer, download).await;
    let asked = rig.approver.requests().len();
    assert!(
        matches!(result, Err(KError::PolicyDenied(_))) && asked == 0,
        "open finding I5-07: a download over {} was not denied outright \
         ({asked} questions): {result:?}",
        socket.display()
    );
}
