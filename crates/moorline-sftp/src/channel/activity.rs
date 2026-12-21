//! Watches the stream of an SFTP channel: when the server last sent anything and whether the
//! stream has ended. A request is stalled only when the whole channel is silent, so a slow but
//! moving link (16 MiB in flight over a thin pipe) never times out a request.

use moorline_api::ssh::ChannelIo;
use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::task::{Context, Poll};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::time::Instant;

/// Shared by an [`ActivityStream`] and the channel that owns it.
#[derive(Debug)]
pub(crate) struct Activity {
    origin: Instant,
    /// Milliseconds after `origin` when the last byte arrived.
    last_read_ms: AtomicU64,
    closed: AtomicBool,
    /// Given up after a stall: the connection under it is suspect too, not only the channel.
    stalled: AtomicBool,
}

impl Activity {
    pub(crate) fn new() -> Self {
        Self {
            origin: Instant::now(),
            last_read_ms: AtomicU64::new(0),
            closed: AtomicBool::new(false),
            stalled: AtomicBool::new(false),
        }
    }

    fn touch(&self) {
        let now = u64::try_from(self.origin.elapsed().as_millis()).unwrap_or(u64::MAX);
        self.last_read_ms.store(now, Ordering::Relaxed);
    }

    fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
    }

    /// The server stopped answering: the channel is given up like a closed one, so requests
    /// waiting on it fail at once and the next caller reopens it instead of waiting again.
    pub(crate) fn abandon(&self) {
        self.stalled.store(true, Ordering::SeqCst);
        self.close();
    }

    /// The channel was given up because the server stopped answering (see [`Self::abandon`]).
    pub(crate) fn is_stalled(&self) -> bool {
        self.stalled.load(Ordering::SeqCst)
    }

    /// The stream ended or failed: every request on it fails, the channel must be reopened.
    pub(crate) fn is_closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    /// How long the server has been silent, counting from `since` at the earliest.
    pub(crate) fn silent_since(&self, since: Instant) -> Duration {
        let last = self.origin + Duration::from_millis(self.last_read_ms.load(Ordering::Relaxed));
        last.max(since).elapsed()
    }
}

/// A [`ChannelIo`] that reports reads and the end of the stream to an [`Activity`].
pub(crate) struct ActivityStream {
    io: ChannelIo,
    activity: Arc<Activity>,
}

impl ActivityStream {
    pub(crate) fn new(io: ChannelIo, activity: Arc<Activity>) -> Self {
        Self { io, activity }
    }
}

impl AsyncRead for ActivityStream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let before = buf.filled().len();
        let wanted = buf.remaining() > 0;
        let polled = self.io.as_mut().poll_read(cx, buf);
        match &polled {
            Poll::Ready(Ok(())) if buf.filled().len() > before => self.activity.touch(),
            // Nothing read into a buffer with room: end of stream.
            Poll::Ready(Ok(())) if wanted => self.activity.close(),
            Poll::Ready(Err(_)) => self.activity.close(),
            Poll::Ready(Ok(())) | Poll::Pending => {}
        }
        polled
    }
}

impl AsyncWrite for ActivityStream {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let polled = self.io.as_mut().poll_write(cx, buf);
        if let Poll::Ready(Err(_)) = &polled {
            self.activity.close();
        }
        polled
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.io.as_mut().poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.activity.close();
        self.io.as_mut().poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[tokio::test]
    async fn reads_count_as_activity_and_eof_closes() {
        let (near, mut far) = tokio::io::duplex(64);
        let activity = Arc::new(Activity::new());
        let mut stream = ActivityStream::new(Box::pin(near), Arc::clone(&activity));
        let started = Instant::now();
        tokio::time::sleep(Duration::from_millis(30)).await;
        far.write_all(b"hi").await.unwrap();
        let mut buf = [0u8; 2];
        stream.read_exact(&mut buf).await.unwrap();
        assert!(activity.silent_since(started) < Duration::from_millis(30));
        assert!(!activity.is_closed());
        drop(far);
        let mut rest = Vec::new();
        stream.read_to_end(&mut rest).await.unwrap();
        assert!(activity.is_closed());
    }

    #[test]
    fn silence_counts_from_the_later_of_last_read_and_since() {
        let activity = Activity::new();
        let future = Instant::now() + Duration::from_secs(60);
        assert_eq!(activity.silent_since(future), Duration::ZERO);
    }
}
