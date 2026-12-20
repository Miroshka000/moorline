use super::rig::Rig;
use moorline_api::KError;
use moorline_api::agent::{AskReason, LocalAccessMode, ToolName};
use moorline_testkit::ScriptedApprover;
use serde_json::{Value, json};
use std::path::Path;

fn upload(folder: &Path, to: &str) -> Value {
    json!({
        "source": {"type": "local", "path": folder.to_str().unwrap()},
        "destination": {"type": "remote", "host": "staging", "path": to},
        "recursive": true
    })
}

#[tokio::test]
async fn env_and_ssh_inside_an_uploaded_folder_ask_even_in_auto() {
    let rig = Rig::with(ScriptedApprover::allowing());
    rig.settings(|s| s.local_access = LocalAccessMode::Auto)
        .await;
    let project = rig.dirs.path().join("proj");
    std::fs::create_dir_all(project.join("src")).unwrap();
    std::fs::write(project.join("src").join("main.rs"), "fn main() {}").unwrap();
    rig.call("t", ToolName::Transfer, upload(&project, "/srv/upload"))
        .await
        .unwrap();
    assert!(
        rig.approver.requests().is_empty(),
        "a clean folder in Auto runs"
    );

    std::fs::write(project.join(".env"), "TOKEN=x").unwrap();
    std::fs::create_dir(project.join(".ssh")).unwrap();
    std::fs::write(project.join(".ssh").join("id_ed25519"), "key").unwrap();
    rig.call("t", ToolName::Transfer, upload(&project, "/srv/upload2"))
        .await
        .unwrap();
    let asked = rig.approver.requests();
    assert_eq!(asked.len(), 1);
    assert!(!asked[0].grantable, "what is inside cannot be granted");
    let sensitive: Vec<&str> = asked[0]
        .reasons
        .iter()
        .filter_map(|r| match r {
            AskReason::SensitivePath(path) => Some(path.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(sensitive.len(), 2, "{sensitive:?}");
    assert!(sensitive.iter().any(|p| p.ends_with("/proj/.env")));
    assert!(
        sensitive
            .iter()
            .any(|p| p.ends_with("/proj/.ssh/id_ed25519"))
    );
    assert!(
        asked[0].detail.contains("5 files and folders inside"),
        "{}",
        asked[0].detail
    );
}

#[tokio::test]
async fn moorline_files_are_never_copied_either_way() {
    let rig = Rig::with(ScriptedApprover::allowing());
    rig.settings(|s| s.local_access = LocalAccessMode::Auto)
        .await;
    std::fs::create_dir_all(rig.config_dir()).unwrap();
    std::fs::write(rig.config_dir().join("agent.token"), "token").unwrap();
    let everything = rig
        .call("t", ToolName::Transfer, upload(rig.dirs.path(), "/srv/all"))
        .await;
    assert!(
        matches!(everything, Err(KError::PolicyDenied(_))),
        "{everything:?}"
    );
    let into_config = json!({
        "source": {"type": "remote", "host": "staging", "path": "/etc/hostname"},
        "destination": {"type": "local", "path": rig.config_dir().join("app_path").to_str().unwrap()}
    });
    let denied = rig.call("t", ToolName::Transfer, into_config).await;
    assert!(matches!(denied, Err(KError::PolicyDenied(_))), "{denied:?}");
    assert!(
        rig.approver.requests().is_empty(),
        "nobody is asked about Moorline's files"
    );
}

#[tokio::test]
async fn a_transfer_is_seen_only_by_the_client_that_started_it() {
    let rig = Rig::with(ScriptedApprover::allowing());
    let file = rig.dirs.path().join("report.txt");
    std::fs::write(&file, "report").unwrap();
    let send = json!({
        "source": {"type": "local", "path": file.to_str().unwrap()},
        "destination": {"type": "remote", "host": "staging", "path": "/tmp/report.txt"}
    });
    let id = rig.call("a", ToolName::Transfer, send).await.unwrap();
    let asked = rig.approver.requests();
    assert_eq!(
        asked.len(),
        1,
        "a local file asks in the default local mode"
    );
    assert!(asked[0].grantable);
    let status = rig
        .call("a", ToolName::TransferStatus, json!({"transfer": id}))
        .await
        .unwrap();
    assert_eq!(status["id"], id);
    let foreign = rig
        .call("b", ToolName::TransferStatus, json!({"transfer": id}))
        .await;
    assert!(matches!(foreign, Err(KError::NotFound(_))), "{foreign:?}");
}

/// Streams, verbatim and device prefixes, and UNC paths back to this machine reach the same
/// files: they are denied like the plain path, not merely asked about.
#[cfg(windows)]
#[tokio::test]
async fn moorline_files_behind_other_spellings_are_denied_too() {
    let rig = Rig::with(ScriptedApprover::allowing());
    let config_dir = rig.config_dir();
    std::fs::create_dir_all(&config_dir).unwrap();
    std::fs::write(config_dir.join("agent.token"), "token").unwrap();
    std::fs::write(config_dir.join("app_path"), "moorline.exe").unwrap();
    let config = config_dir.to_str().unwrap().to_owned();
    let below_drive = config.get(2..).unwrap().to_owned();
    for path in [
        format!(r"{config}\agent.token::$DATA"),
        format!(r"{config}\app_path::$DATA"),
        format!(r"\\?\{config}\app_path"),
        format!(r"\\localhost\C$\{below_drive}\agent.token"),
    ] {
        let req = json!({
            "source": {"type": "local", "path": path},
            "destination": {"type": "remote", "host": "staging", "path": "/tmp/x"}
        });
        let denied = rig.call("t", ToolName::Transfer, req).await;
        assert!(
            matches!(denied, Err(KError::PolicyDenied(_))),
            "{path}: {denied:?}"
        );
    }
    assert!(rig.approver.requests().is_empty(), "nobody is asked");
}
