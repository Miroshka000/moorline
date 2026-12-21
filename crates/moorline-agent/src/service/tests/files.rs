use super::rig::Rig;
use moorline_api::KError;
use moorline_api::agent::{AskReason, PermissionRule, RuleAction, ToolClass, ToolName};
use moorline_api::ids::HostId;
use moorline_api::model::AuditOutcome;
use moorline_api::sftp::RemoteFs;
use moorline_api::ssh::ConnectOptions;
use moorline_testkit::ScriptedApprover;
use moorline_testkit::fixtures::ids;
use serde_json::json;
use std::sync::Arc;

#[tokio::test]
async fn a_deny_on_fs_read_closes_the_file_to_transfer_and_logs_too() {
    let rig = Rig::with(ScriptedApprover::allowing());
    let read = json!({"host": "staging", "path": "/etc/shadow"});
    let denied = rig.call("t", ToolName::FsRead, read).await;
    assert!(
        matches!(denied, Err(KError::PolicyDenied(ref rule)) if rule.contains("fs_read(/etc/shadow)")),
        "{denied:?}"
    );
    let download = json!({
        "source": {"type": "remote", "host": "staging", "path": "/etc/../etc/shadow"},
        "destination": {"type": "local", "path": rig.dirs.path().join("shadow").to_str().unwrap()}
    });
    let copied = rig.call("t", ToolName::Transfer, download).await;
    assert!(matches!(copied, Err(KError::PolicyDenied(_))), "{copied:?}");
    let log = json!({"host": "staging", "source": {"source": "file", "path": "/etc/shadow"}});
    let tailed = rig.call("t", ToolName::Logs, log).await;
    assert!(matches!(tailed, Err(KError::PolicyDenied(_))), "{tailed:?}");
    assert_eq!(rig.last_outcome().await, AuditOutcome::DeniedByPolicy);
    assert!(rig.approver.requests().is_empty());
}

/// The fake file system of `host`, to set up links.
async fn remote_fs(rig: &Rig, host: HostId) -> Arc<dyn RemoteFs> {
    let lease = rig
        .fake
        .core
        .sessions
        .connect(host, ConnectOptions::default())
        .await
        .unwrap();
    rig.fake.core.fs.fs(lease.id).await.unwrap()
}

#[tokio::test]
async fn a_link_cannot_lead_a_read_past_a_deny_rule() {
    let rig = Rig::with(ScriptedApprover::allowing());
    let fs = remote_fs(&rig, ids::STAGING).await;
    fs.symlink("/etc", "/srv/etc-link").await.unwrap();
    let read = json!({"host": "staging", "path": "/srv/etc-link/shadow"});
    let denied = rig.call("t", ToolName::FsRead, read).await;
    assert!(matches!(denied, Err(KError::PolicyDenied(_))), "{denied:?}");
}

#[tokio::test]
async fn writing_where_code_runs_asks_in_auto_edits() {
    let rig = Rig::with(ScriptedApprover::allowing());
    let cron = json!({"host": "web-1", "path": "/etc/cron.d/backup", "content": "* * * * * root true\n", "create_dirs": true});
    rig.call("t", ToolName::FsWrite, cron).await.unwrap();
    let asked = rig.approver.requests();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(
        asked[0].reasons,
        [AskReason::CodePath("/etc/cron.d/backup".into())]
    );
    assert!(asked[0].grantable);
    assert!(
        asked[0].detail.contains("* * * * * root true"),
        "{}",
        asked[0].detail
    );
    let written = rig
        .fake
        .fs_world
        .read_file(ids::WEB_1, "/etc/cron.d/backup");
    assert_eq!(written.as_deref(), Some(&b"* * * * * root true\n"[..]));

    let site = json!({"host": "web-1", "path": "/srv/www/index.html", "content": "<h1>new</h1>"});
    rig.call("t", ToolName::FsWrite, site).await.unwrap();
    assert_eq!(
        rig.approver.requests().len(),
        1,
        "a plain deploy runs without asking"
    );
}

#[tokio::test]
async fn writing_through_a_linked_ssh_folder_still_asks() {
    let rig = Rig::with(ScriptedApprover::allowing());
    let fs = remote_fs(&rig, ids::WEB_1).await;
    fs.mkdir("/srv/keys", false).await.unwrap();
    fs.remove("/home/deploy/.ssh", true).await.unwrap();
    fs.symlink("/srv/keys", "/home/deploy/.ssh").await.unwrap();
    let key = json!({"host": "web-1", "path": "/home/deploy/.ssh/authorized_keys", "content": "ssh-ed25519 AAAA x\n"});
    rig.call("t", ToolName::FsWrite, key).await.unwrap();
    let asked = rig.approver.requests();
    assert_eq!(
        asked.len(),
        1,
        "the written path is a code path even when its real one is not"
    );
    assert!(
        asked[0].reasons.contains(&AskReason::CodePath(
            "/home/deploy/.ssh/authorized_keys".into()
        )),
        "{:?}",
        asked[0].reasons
    );
}

#[tokio::test]
async fn a_folder_rename_is_exec_and_a_recursive_remove_meets_rules_inside() {
    let rig = Rig::with(ScriptedApprover::allowing());
    let rename = json!({"host": "web-1", "op": {"op": "rename", "from": "/srv/releases/1", "to": "/srv/old"}});
    rig.call("t", ToolName::FsOp, rename).await.unwrap();
    let asked = rig.approver.requests();
    assert_eq!((asked.len(), asked[0].class), (1, ToolClass::Exec));
    let file = json!({"host": "web-1", "op": {"op": "rename", "from": "/srv/old/VERSION", "to": "/srv/old/V"}});
    rig.call("t", ToolName::FsOp, file).await.unwrap();
    assert_eq!(
        rig.approver.requests().len(),
        1,
        "a file rename is a plain write"
    );

    let rule = PermissionRule::parse(
        "fs_write(/srv/releases/2/VERSION)",
        RuleAction::Deny,
        Default::default(),
    )
    .unwrap();
    rig.settings(|s| s.rules.push(rule)).await;
    let remove = json!({"host": "staging", "op": {"op": "remove", "path": "/srv/releases", "recursive": true}});
    let denied = rig.call("t", ToolName::FsOp, remove).await;
    assert!(matches!(denied, Err(KError::PolicyDenied(_))), "{denied:?}");
    assert!(
        rig.fake
            .fs_world
            .read_file(ids::STAGING, "/srv/releases/2/VERSION")
            .is_some()
    );
}

#[tokio::test]
async fn reads_page_by_lines_and_writes_keep_others_changes() {
    let rig = Rig::new();
    let first = json!({"host": "web-1", "path": "/var/log/app.log", "max_lines": 2});
    let page = rig.call("t", ToolName::FsRead, first).await.unwrap();
    assert_eq!(
        page["content"].as_str().unwrap().lines().count(),
        2,
        "{page}"
    );
    assert!(page["sha256"].is_null());
    let next = json!({"host": "web-1", "path": "/var/log/app.log", "max_lines": 1, "cursor": page["next_cursor"]});
    let second = rig.call("t", ToolName::FsRead, next).await.unwrap();
    assert_eq!(second["offset_line"], 2);
    assert!(
        second["content"]
            .as_str()
            .unwrap()
            .contains("request 3 handled")
    );
    let by_line = json!({"host": "web-1", "path": "/var/log/app.log", "offset_line": 299});
    let last = rig.call("t", ToolName::FsRead, by_line).await.unwrap();
    assert!(
        last["content"]
            .as_str()
            .unwrap()
            .contains("request 300 handled")
    );
    assert!(last["next_cursor"].is_null());

    let whole = json!({"host": "web-1", "path": "/home/deploy/notes.txt"});
    let notes = rig.call("t", ToolName::FsRead, whole).await.unwrap();
    let sha = notes["sha256"].as_str().unwrap().to_owned();
    let write = |sha: &str| json!({"host": "web-1", "path": "/home/deploy/notes.txt", "content": "Deploy on Fridays.\n", "expect_sha256": sha});
    rig.call("t", ToolName::FsWrite, write(&sha)).await.unwrap();
    let stale = rig.call("t", ToolName::FsWrite, write(&sha)).await;
    assert!(matches!(stale, Err(KError::Conflict(_))), "{stale:?}");

    let env = json!({"host": "web-1", "path": "/home/deploy/app/.env"});
    let env = rig.call("t", ToolName::FsRead, env).await.unwrap();
    let text = env["content"].as_str().unwrap();
    assert!(!text.contains("s3cr3t"), "{text}");
    let back = json!({"host": "web-1", "path": "/home/deploy/app/.env", "content": text});
    let refused = rig.call("t", ToolName::FsWrite, back).await;
    assert!(matches!(refused, Err(KError::Invalid(_))), "{refused:?}");
}

#[tokio::test]
async fn folders_are_listed_by_pages() {
    let rig = Rig::new();
    let first = json!({"host": "web-1", "path": "/srv", "limit": 2});
    let page = rig.call("t", ToolName::FsList, first).await.unwrap();
    let names: Vec<&str> = page["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["current", "releases"]);
    let rest = json!({"host": "web-1", "path": "/srv", "cursor": page["next_cursor"]});
    let rest = rig.call("t", ToolName::FsList, rest).await.unwrap();
    assert_eq!(rest["entries"][0]["name"], "www");
    assert!(rest["next_cursor"].is_null());
}
