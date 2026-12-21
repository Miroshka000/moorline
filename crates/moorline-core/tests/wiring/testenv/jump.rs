//! A host behind the bastion: the chain comes from the vault, every hop's host key is checked,
//! and exec, SFTP and forwards run over the jump.

use crate::support::forwards::{bound_port, local};
use crate::support::net::http_get;
use crate::support::servers::{add_host, add_host_behind, add_key, connect, run, testenv};
use crate::support::{Rig, unique};
use bytes::Bytes;
use moorline_testkit::Asked;
use moorline_testkit::env::{NGINX_HOST, NGINX_MARKER, NGINX_PORT, Server};

#[tokio::test]
#[ignore = "needs testenv"]
async fn target_b_is_reached_through_the_bastion() {
    let env = testenv().await;
    let (rig, core) = Rig::unlocked().await;
    let key = add_key(&core, &env).await;
    let bastion = add_host(&core, &env, Server::Bastion, key).await;
    let target = add_host_behind(&core, &env, Server::TargetB, key, bastion.id).await;

    let lease = connect(&core, target.id).await;
    let mut asked: Vec<_> = rig
        .interaction
        .asked()
        .into_iter()
        .filter_map(|q| match q {
            Asked::HostKey(q) => Some((q.host, q.fingerprint)),
            Asked::Prompt(_) | Asked::AgentSignature(_) => None,
        })
        .collect();
    asked.sort();
    let mut expected = vec![
        (
            bastion.id,
            env.host_key_fingerprint(Server::Bastion).unwrap(),
        ),
        (
            target.id,
            env.host_key_fingerprint(Server::TargetB).unwrap(),
        ),
    ];
    expected.sort();
    assert_eq!(asked, expected, "each hop's own key, asked once");

    let hostname = run(&core, &lease, "hostname").await;
    assert_eq!(hostname.stdout.trim(), "target-b");
    let fs = core.fs.fs(lease.id).await.unwrap();
    let path = format!("/tmp/{}", unique("jump"));
    let text = Bytes::from_static(b"through the bastion");
    fs.write_file(&path, text.clone(), None, None)
        .await
        .unwrap();
    assert_eq!(fs.read_range(&path, 0, 64).await.unwrap(), text);
    fs.remove(&path, false).await.unwrap();

    let id = core
        .forwards
        .open(local(target.id, NGINX_HOST, NGINX_PORT))
        .await
        .unwrap();
    assert!(http_get(bound_port(&core, id)).await.contains(NGINX_MARKER));
    core.forwards.close(id).await.unwrap();
}
