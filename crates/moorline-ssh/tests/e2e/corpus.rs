//! The shell-injection corpus of `moorline-api` goes into cwd, env values and arguments and
//! reaches the command unchanged, for login shells bash, fish and tcsh. Every command runs in a
//! sandbox folder with `HOME` inside it, so even a quoting bug could only touch the sandbox.

use crate::common::{Rig, request, unique};
use futures::StreamExt;
use moorline_api::ids::SessionId;
use moorline_api::shell::{EnvName, RemotePath, command_line};
use moorline_api::ssh::{ExecRequest, SessionManager};
use moorline_testkit::corpus;
use moorline_testkit::env::{FISH_USER, Server, TCSH_USER, TestKey, USER};

/// Channels used at once per user; well under the servers' `MaxSessions`.
const PARALLEL: usize = 8;

struct Sandbox {
    root: String,
    home: String,
}

impl Sandbox {
    fn request(&self, command: String) -> ExecRequest {
        let mut req = request(&command);
        req.cwd = Some(RemotePath::new(self.root.clone()).unwrap());
        req.env
            .insert(EnvName::new("HOME").unwrap(), self.home.clone());
        req
    }
}

async fn run(rig: &Rig, session: SessionId, req: ExecRequest) -> String {
    let what = req.command.clone();
    let out = rig.ssh.exec(session, req).await.unwrap();
    assert_eq!(out.exit_code, Some(0), "`{what}`: {out:?}");
    out.stdout
}

async fn check(rig: &Rig, session: SessionId, sandbox: &Sandbox, user: &str, entry: &str) {
    let printf = command_line(["printf", "%s", entry]).unwrap();
    let argument = run(rig, session, sandbox.request(printf)).await;
    assert_eq!(argument, entry, "{user}: argument {entry:?}");

    let mut env = sandbox.request("printenv P1_VALUE".into());
    env.env
        .insert(EnvName::new("P1_VALUE").unwrap(), entry.to_owned());
    assert_eq!(
        run(rig, session, env).await,
        format!("{entry}\n"),
        "{user}: env {entry:?}"
    );

    // Line breaks cannot be in a `RemotePath`; every other entry becomes a folder.
    let Ok(folder) = RemotePath::new(format!("{}/{entry}", sandbox.root)) else {
        return;
    };
    let mkdir = command_line(["mkdir", "-p", "--", folder.as_str()]).unwrap();
    run(rig, session, sandbox.request(mkdir)).await;
    let mut pwd = sandbox.request("pwd".into());
    pwd.cwd = Some(folder.clone());
    assert_eq!(
        run(rig, session, pwd).await,
        format!("{folder}\n"),
        "{user}: cwd {entry:?}"
    );
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn the_injection_corpus_reaches_commands_unchanged_for_bash_fish_and_tcsh() {
    let rig = Rig::new();
    let key = rig.key(TestKey::Ed25519).await;
    for user in [USER, FISH_USER, TCSH_USER] {
        let host = rig.host(Server::TargetB, user, Some(key)).await;
        let lease = rig.connect(host.id).await;
        let root = format!("/tmp/{}", unique("corpus"));
        let sandbox = Sandbox {
            home: format!("{root}/home"),
            root,
        };
        let mkdir = command_line(["mkdir", "-p", "--", &sandbox.home]).unwrap();
        let out = rig.ssh.exec(lease.id, request(&mkdir)).await.unwrap();
        assert_eq!(out.exit_code, Some(0), "{out:?}");

        futures::stream::iter(corpus::all())
            .map(|entry| check(&rig, lease.id, &sandbox, user, entry))
            .buffer_unordered(PARALLEL)
            .collect::<Vec<()>>()
            .await;

        let cleanup = command_line(["rm", "-rf", "--", &sandbox.root]).unwrap();
        rig.run(lease.id, &cleanup).await;
    }
}
