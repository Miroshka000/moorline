//! Input for the shell: keys, pastes, model replies and resizes go through one unbounded queue
//! to the shell's bounded channel, in order, without the UI ever waiting on it.

use bytes::Bytes;
use moorline_api::ssh::ShellInput;
use moorline_api::term::TermSize;
use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::sync::mpsc;

/// Queued bytes past which replies of the terminal model are dropped: a remote that floods
/// queries (`ESC [ 6 n`) while never reading its input must not grow the queue without end.
/// What the user types or pastes is never dropped.
const MAX_QUEUED_REPLY_BYTES: usize = 1 << 20;

/// Cheap to clone; every clone feeds the same shell.
#[derive(Clone)]
pub(crate) struct ShellWriter {
    queue: mpsc::UnboundedSender<ShellInput>,
    /// Data bytes queued and not yet taken by the shell.
    queued: Arc<AtomicUsize>,
}

impl ShellWriter {
    /// A writer and the task that forwards its queue into `input`. The task ends when the shell
    /// stops reading or every writer is dropped.
    pub(crate) fn new(input: mpsc::Sender<ShellInput>) -> (Self, impl Future<Output = ()> + Send) {
        let (queue, mut pending) = mpsc::unbounded_channel();
        let queued = Arc::new(AtomicUsize::new(0));
        let taken = queued.clone();
        let forward = async move {
            while let Some(item) = pending.recv().await {
                let len = data_len(&item);
                let sent = input.send(item).await;
                taken.fetch_sub(len, Ordering::Relaxed);
                if sent.is_err() {
                    break;
                }
            }
        };
        (Self { queue, queued }, forward)
    }

    /// Queues bytes; false once the shell is gone.
    pub(crate) fn send(&self, bytes: Vec<u8>) -> bool {
        if bytes.is_empty() {
            return true;
        }
        let len = bytes.len();
        self.queued.fetch_add(len, Ordering::Relaxed);
        let sent = self
            .queue
            .send(ShellInput::Data(Bytes::from(bytes)))
            .is_ok();
        if !sent {
            self.queued.fetch_sub(len, Ordering::Relaxed);
        }
        sent
    }

    /// Queues a reply of the terminal model, or drops it while the shell is not reading its
    /// input; false once the shell is gone.
    pub(crate) fn send_reply(&self, bytes: Vec<u8>) -> bool {
        if !bytes.is_empty() && self.queued.load(Ordering::Relaxed) > MAX_QUEUED_REPLY_BYTES {
            tracing::debug!(
                bytes = bytes.len(),
                "terminal reply dropped: the shell is not reading its input"
            );
            return !self.queue.is_closed();
        }
        self.send(bytes)
    }

    pub(crate) fn resize(&self, size: TermSize) -> bool {
        self.queue
            .send(ShellInput::Resize {
                cols: size.cols,
                rows: size.rows,
                pixel_width: size.cols.saturating_mul(size.cell_width_px),
                pixel_height: size.rows.saturating_mul(size.cell_height_px),
            })
            .is_ok()
    }
}

fn data_len(item: &ShellInput) -> usize {
    match item {
        ShellInput::Data(bytes) => bytes.len(),
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn input_keeps_its_order_and_stops_with_the_shell() {
        let (input, mut shell) = mpsc::channel(1);
        let (writer, forward) = ShellWriter::new(input);
        let task = tokio::spawn(forward);
        assert!(writer.send(b"ls".to_vec()));
        assert!(writer.resize(TermSize {
            cols: 100,
            rows: 30,
            cell_width_px: 9,
            cell_height_px: 18,
        }));
        assert!(writer.send(b"\r".to_vec()));
        let mut got = Vec::new();
        for _ in 0..3 {
            got.push(shell.recv().await.unwrap());
        }
        assert!(matches!(&got[0], ShellInput::Data(b) if b.as_ref() == b"ls"));
        assert!(matches!(
            got[1],
            ShellInput::Resize {
                cols: 100,
                rows: 30,
                pixel_width: 900,
                pixel_height: 540
            }
        ));
        assert!(matches!(&got[2], ShellInput::Data(b) if b.as_ref() == b"\r"));
        drop(shell);
        writer.send(b"x".to_vec());
        task.await.unwrap();
        assert!(!writer.send(b"y".to_vec()), "the shell is gone");
    }

    #[test]
    fn replies_stop_queueing_while_the_shell_does_not_read() {
        let (input, _shell) = mpsc::channel(1);
        let (writer, _forward) = ShellWriter::new(input);
        let reply = 300_000;
        for _ in 0..20 {
            assert!(writer.send_reply(vec![b'r'; reply]));
        }
        let queued = writer.queued.load(Ordering::Relaxed);
        assert!(
            queued <= MAX_QUEUED_REPLY_BYTES + reply,
            "{queued} bytes queued"
        );
        assert!(writer.send(vec![b'k'; 10]), "typing is never dropped");
        assert_eq!(writer.queued.load(Ordering::Relaxed), queued + 10);
    }
}
