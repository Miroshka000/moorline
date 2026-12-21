//! `--headless-agent` on the real backends: the vault opens from the keyring, reads are served,
//! and what needs a human is refused without asking the window's dialogs.

use crate::support::servers::{add_host, add_key, connect, request, testenv, trust};
use crate::support::{Rig, STEP, cx, unique};
use moorline_api::KError;
use moorline_api::agent::{ToolName, dispatch};
use moorline_api::shell::quote_posix;
use moorline_api::ssh::ConnectOptions;
use moorline_api::store::VaultStatus;
use moorline_testkit::env::{APP_LOG, Server};
use serde_json::json;

#[tokio::test]
#[ignore = "needs testenv"]
async fn headless_serves_reads_and_refuses_what_needs_a_human() {
    let env = testenv().await;
    let (rig, core) = Rig::unlocked().await;
    let key = add_key(&core, &env).await;
    let host = add_host(&core, &env, Server::TargetA, key).await;
    drop(core);

    let headless = rig.open_headless().await;
    assert_eq!(
        headless.vault.status(),
        VaultStatus::Unlocked,
        "from the keyring"
    );
    let opts = ConnectOptions {
        reuse: true,
        timeout: Some(STEP),
        initiator: Some(cx().client),
    };
    let unknown_key = headless.sessions.connect(host.id, opts).await;
    assert!(
        matches!(unknown_key, Err(KError::HostKeyRejected { .. })),
        "nobody can check a new host key: {unknown_key:?}"
    );

    // Once the user trusted the key in the window, reads are served...
    trust(&headless, &env, &host, Server::TargetA).await;
    let id = host.id.to_string();
    let read = json!({ "host": id, "path": APP_LOG, "max_lines": 1 });
    let read = dispatch(&*headless.agent, &cx(), ToolName::FsRead, read).await;
    assert!(read.is_ok_and(|r| r["content"].as_str().is_some_and(|c| !c.is_empty())));
    // ...and a command that needs approval is refused at once.
    let marker = quote_posix(&format!("/tmp/{}", unique("headless"))).unwrap();
    let touch = json!({ "host": id, "command": format!("touch {marker}") });
    let touch = dispatch(&*headless.agent, &cx(), ToolName::Exec, touch).await;
    assert!(matches!(touch, Err(KError::UserDenied)), "{touch:?}");

    assert!(
        rig.interaction.asked().is_empty(),
        "the window's dialogs are never used"
    );
    assert!(rig.approver.requests().is_empty());
    let lease = connect(&headless, host.id).await;
    let absent = request(&format!("test ! -e {marker}"));
    let absent = headless.sessions.exec(lease.id, absent).await.unwrap();
    assert_eq!(absent.exit_code, Some(0), "nothing ran");
}
