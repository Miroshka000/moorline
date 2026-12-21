//! An app with no `IpcServer` behind it: it answers `Hello` and `ListTools` from a script, so a
//! test can tell what the app sent from what the bridge would make up on its own.

use super::IpcEndpoint;
use moorline_api::agent::ToolInfo;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::task::JoinHandle;

pub struct ScriptedApp {
    task: JoinHandle<()>,
}

impl ScriptedApp {
    /// Serves `tools` as the catalog at `endpoint` until dropped.
    pub fn listing(endpoint: &IpcEndpoint, tools: Vec<ToolInfo>) -> Self {
        let tools = serde_json::to_value(tools).unwrap();
        Self {
            task: listen(endpoint, tools),
        }
    }
}

impl Drop for ScriptedApp {
    fn drop(&mut self) {
        self.task.abort();
    }
}

#[cfg(unix)]
fn listen(endpoint: &IpcEndpoint, tools: Value) -> JoinHandle<()> {
    let path = std::path::PathBuf::from(endpoint.as_os_str());
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let listener = tokio::net::UnixListener::bind(&path).unwrap();
    tokio::spawn(async move {
        loop {
            let (stream, _) = listener.accept().await.unwrap();
            tokio::spawn(converse(stream, tools.clone()));
        }
    })
}

#[cfg(windows)]
fn listen(endpoint: &IpcEndpoint, tools: Value) -> JoinHandle<()> {
    use tokio::net::windows::named_pipe::ServerOptions;
    let name = endpoint.as_os_str().to_owned();
    let mut server = ServerOptions::new()
        .first_pipe_instance(true)
        .create(&name)
        .unwrap();
    tokio::spawn(async move {
        loop {
            server.connect().await.unwrap();
            let next = ServerOptions::new().create(&name).unwrap();
            tokio::spawn(converse(
                std::mem::replace(&mut server, next),
                tools.clone(),
            ));
        }
    })
}

async fn converse(stream: impl AsyncRead + AsyncWrite, tools: Value) {
    let (read, mut write) = tokio::io::split(stream);
    let mut lines = BufReader::new(read).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let frame: Value = serde_json::from_str(&line).unwrap();
        let answer = match frame["type"].as_str() {
            Some("hello") => {
                json!({"type": "hello_ok", "app_version": "scripted", "headless": false})
            }
            Some("list_tools") => json!({"type": "tools", "id": frame["id"], "tools": tools}),
            other => panic!("the scripted app has no answer to {other:?}"),
        };
        let sent = write.write_all(format!("{answer}\n").as_bytes()).await;
        if sent.is_err() {
            return;
        }
    }
}
