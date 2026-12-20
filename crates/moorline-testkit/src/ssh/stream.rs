//! What runs behind a fake `exec_stream`, and output caps of `exec`.

use super::CannedOutput;
use async_trait::async_trait;
use moorline_api::KResult;
use moorline_api::ssh::RemoteProcess;
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::sync::Notify;

/// Buffer of each in-memory pipe.
pub(super) const PIPE_BYTES: usize = 64 * 1024;

/// `cat` echoes stdin; anything else prints its canned output after its run time.
pub(super) async fn run_stream(
    canned: Option<CannedOutput>,
    mut stdin: DuplexStream,
    mut stdout: DuplexStream,
    mut stderr: DuplexStream,
) -> Option<i32> {
    let Some(canned) = canned else {
        let mut buf = vec![0; PIPE_BYTES];
        loop {
            let read = stdin.read(&mut buf).await.ok()?;
            if read == 0 {
                return Some(0);
            }
            stdout.write_all(&buf[..read]).await.ok()?;
        }
    };
    tokio::time::sleep(canned.duration).await;
    stdout.write_all(canned.stdout.as_bytes()).await.ok()?;
    stderr.write_all(canned.stderr.as_bytes()).await.ok()?;
    Some(canned.exit_code)
}

/// Cuts `text` to at most `limit` bytes on a character boundary.
pub(super) fn cut(text: String, limit: Option<usize>) -> (String, bool) {
    match limit {
        Some(limit) if text.len() > limit => {
            let mut end = limit;
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            (text[..end].to_owned(), true)
        }
        _ => (text, false),
    }
}

#[derive(Default)]
pub(super) struct FakeProcess {
    pub(super) notify: Notify,
}

#[async_trait]
impl RemoteProcess for FakeProcess {
    async fn kill(&self) -> KResult<()> {
        self.notify.notify_one();
        Ok(())
    }
}
