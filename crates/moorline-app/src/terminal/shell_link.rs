use bytes::Bytes;
use moorline_api::KResult;
use moorline_api::core::Core;
use moorline_api::ids::{HostId, SessionId};
use moorline_api::ssh::{ConnectOptions, PtyRequest, SessionLease, ShellHandle, ShellInput};
use moorline_api::term::{ADVANCE_CHUNK_BYTES, TermSize, TerminalModel};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot, watch};

/// `TERM` of every shell the app opens.
const TERM: &str = "xterm-256color";
/// How long opening a session may take before the pane gives up.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

/// What a terminal pane runs: a shell on a saved host, or one on this machine.
#[derive(Debug, Clone, PartialEq)]
pub enum TerminalTarget {
    Host(HostId),
    Local,
}

/// A terminal model behind the lock the output task and the view share.
pub type SharedModel = Arc<Mutex<Box<dyn TerminalModel>>>;

/// Locks the model; a panic elsewhere while holding it leaves a model that is still drawable.
pub fn lock_model(model: &SharedModel) -> MutexGuard<'_, Box<dyn TerminalModel>> {
    model.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A live shell feeding a terminal model. Dropping it closes the shell and releases the session.
pub struct ShellLink {
    pub model: SharedModel,
    pub input: mpsc::Sender<ShellInput>,
    pub session: Option<SessionId>,
    /// Bumped after each burst of output; the view redraws when it changes.
    pub changes: watch::Receiver<u64>,
    /// `Some(exit status)` once the shell ended; the status is `None` without one.
    pub ended: watch::Receiver<Option<Option<i32>>>,
    _lease: Option<SessionLease>,
}

impl ShellLink {
    /// Connects (sharing a live session to the same host), opens a shell and starts feeding the
    /// model. Runs on the backend runtime.
    pub async fn open(
        core: Core,
        target: TerminalTarget,
        size: TermSize,
        scrollback: usize,
    ) -> KResult<Self> {
        let pty = PtyRequest {
            term: TERM.to_owned(),
            cols: size.cols,
            rows: size.rows,
            pixel_width: 0,
            pixel_height: 0,
            env: BTreeMap::new(),
        };
        let (shell, lease) = match target {
            TerminalTarget::Host(host) => {
                let options = ConnectOptions {
                    reuse: true,
                    timeout: Some(CONNECT_TIMEOUT),
                    initiator: None,
                };
                let lease = core.sessions.connect(host, options).await?;
                let shell = core.sessions.open_shell(lease.id, pty).await?;
                (shell, Some(lease))
            }
            TerminalTarget::Local => (core.local_shells.spawn(pty, None, None).await?, None),
        };
        let model: SharedModel = Arc::new(Mutex::new(core.terminals.create(size, scrollback)));
        Ok(Self::start(shell, model, lease))
    }

    fn start(shell: ShellHandle, model: SharedModel, lease: Option<SessionLease>) -> Self {
        let ShellHandle {
            session,
            input,
            output,
            exit,
            ..
        } = shell;
        let (changed, changes) = watch::channel(0);
        let (ended_tx, ended) = watch::channel(None);
        tokio::spawn(pump_output(
            output,
            exit,
            Arc::clone(&model),
            input.downgrade(),
            changed,
            ended_tx,
        ));
        Self {
            model,
            input,
            session,
            changes,
            ended,
            _lease: lease,
        }
    }
}

/// Feeds output into the model in slices of at most [`ADVANCE_CHUNK_BYTES`], releasing the lock
/// between slices, and writes the model's replies (DA, DSR) back to the shell. It holds the input
/// weakly: when the pane drops its link, the channel closes and the shell ends.
async fn pump_output(
    mut output: mpsc::Receiver<Bytes>,
    exit: oneshot::Receiver<Option<i32>>,
    model: SharedModel,
    input: mpsc::WeakSender<ShellInput>,
    changed: watch::Sender<u64>,
    ended: watch::Sender<Option<Option<i32>>>,
) {
    'output: while let Some(bytes) = output.recv().await {
        for chunk in bytes.chunks(ADVANCE_CHUNK_BYTES) {
            let reply = lock_model(&model).advance(chunk);
            if !reply.is_empty() && !reply_to_shell(&input, reply).await {
                break 'output;
            }
        }
        changed.send_modify(|version| *version += 1);
    }
    let status = exit.await.unwrap_or(None);
    ended.send_replace(Some(status));
    changed.send_modify(|version| *version += 1);
}

/// Sends a terminal reply; `false` once nobody holds the input (the pane is gone).
async fn reply_to_shell(input: &mpsc::WeakSender<ShellInput>, reply: Vec<u8>) -> bool {
    let Some(input) = input.upgrade() else {
        return false;
    };
    input.send(ShellInput::Data(reply.into())).await.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_testkit::fake_core;
    use moorline_testkit::fixtures::ids::WEB_1;

    const SIZE: TermSize = TermSize {
        cols: 80,
        rows: 24,
        cell_width_px: 8,
        cell_height_px: 16,
    };

    fn screen_text(link: &ShellLink) -> String {
        lock_model(&link.model)
            .visible_lines()
            .iter()
            .map(|line| {
                line.runs
                    .iter()
                    .map(|r| r.text.as_str())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    async fn wait_for(link: &mut ShellLink, text: &str) -> bool {
        for _ in 0..50 {
            if screen_text(link).contains(text) {
                return true;
            }
            let _ = tokio::time::timeout(Duration::from_millis(100), link.changes.changed()).await;
        }
        false
    }

    #[tokio::test]
    async fn a_host_shell_echoes_into_the_model() {
        let core = fake_core();
        // The test keeps the core, as the app does: the fake sessions live as long as it.
        let link = ShellLink::open(core.clone(), TerminalTarget::Host(WEB_1), SIZE, 1000).await;
        let Ok(mut link) = link else {
            panic!("the fake host should open a shell");
        };
        assert!(link.session.is_some());
        let typed = Bytes::from_static(b"echo moorline\r");
        assert!(link.input.send(ShellInput::Data(typed)).await.is_ok());
        assert!(
            wait_for(&mut link, "echo moorline").await,
            "{}",
            screen_text(&link)
        );
    }

    #[tokio::test]
    async fn exit_is_reported() {
        let core = fake_core();
        let Ok(mut link) = ShellLink::open(core.clone(), TerminalTarget::Local, SIZE, 1000).await
        else {
            panic!("the fake local shell should start");
        };
        assert!(link.session.is_none());
        let exit = Bytes::from_static(b"exit 3\r");
        assert!(link.input.send(ShellInput::Data(exit)).await.is_ok());
        let ended =
            tokio::time::timeout(Duration::from_secs(5), link.ended.wait_for(Option::is_some))
                .await;
        assert_eq!(
            ended.ok().and_then(|e| e.ok().map(|v| *v)),
            Some(Some(Some(3)))
        );
    }

    #[tokio::test]
    async fn dropping_the_link_ends_the_shell() {
        let core = fake_core();
        let opened = ShellLink::open(core.clone(), TerminalTarget::Host(WEB_1), SIZE, 1000).await;
        let Ok(link) = opened else {
            panic!("the fake host should open a shell");
        };
        let mut ended = link.ended.clone();
        drop(link);
        let finished =
            tokio::time::timeout(Duration::from_secs(5), ended.wait_for(Option::is_some)).await;
        assert!(
            finished.is_ok_and(|seen| seen.is_ok()),
            "a closed tab must not leave its shell running"
        );
    }
}
