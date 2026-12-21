//! The idle timeout of a connection: a transport wrapper that notes since when a read has been
//! waiting for the peer, and a watchdog that cuts the transport once that wait passes the
//! limit. SSH keepalives make a healthy server answer at least once per interval, so a longer
//! wait means a dead peer (a NAT or Wi-Fi drop that sent no FIN). Only waiting counts: when
//! russh stops reading because a channel's reader is slow, the peer is not to blame. Cutting
//! fails pending reads and writes, so russh ends the session even when a write is stuck on a
//! full socket buffer.

use crate::sync::locked;
use std::io;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::task::{Context, Poll, Waker};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::time::Instant;

/// How often the watchdog compares the wait with the limit, as a share of the limit.
const CHECKS_PER_LIMIT: u32 = 10;
/// `waiting_since_ms` when no read is waiting.
const NOT_WAITING: u64 = u64::MAX;

struct WatchState {
    started: Instant,
    /// Milliseconds after `started` since a read has been waiting for data, or [`NOT_WAITING`].
    waiting_since_ms: AtomicU64,
    cut: AtomicBool,
    wakers: Mutex<[Option<Waker>; 2]>,
}

impl WatchState {
    fn now_ms(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(NOT_WAITING - 1)
    }

    fn start_waiting(&self) {
        let now = self.now_ms();
        let _already_waiting = self.waiting_since_ms.compare_exchange(
            NOT_WAITING,
            now,
            Ordering::Relaxed,
            Ordering::Relaxed,
        );
    }

    fn stop_waiting(&self) {
        self.waiting_since_ms.store(NOT_WAITING, Ordering::Relaxed);
    }

    /// How long a read has been waiting for the peer.
    fn wait(&self) -> Duration {
        match self.waiting_since_ms.load(Ordering::Relaxed) {
            NOT_WAITING => Duration::ZERO,
            since => Duration::from_millis(self.now_ms().saturating_sub(since)),
        }
    }

    fn cut(&self) {
        self.cut.store(true, Ordering::SeqCst);
        for waker in locked(&self.wakers).iter_mut().filter_map(Option::take) {
            waker.wake();
        }
    }

    fn check(&self, slot: usize, cx: &Context<'_>) -> io::Result<()> {
        if self.cut.load(Ordering::SeqCst) {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "the server stopped answering",
            ));
        }
        locked(&self.wakers)[slot] = Some(cx.waker().clone());
        Ok(())
    }
}

/// A transport that the matching [`Watchdog`] can cut.
pub(crate) struct Watched<T> {
    inner: T,
    state: Arc<WatchState>,
}

/// Arms the idle timeout of one [`Watched`] transport.
pub(crate) struct Watchdog(Weak<WatchState>);

/// Wraps `inner`; the watchdog does nothing until [`Watchdog::arm`].
pub(crate) fn watch<T>(inner: T) -> (Watched<T>, Watchdog) {
    let state = Arc::new(WatchState {
        started: Instant::now(),
        waiting_since_ms: AtomicU64::new(NOT_WAITING),
        cut: AtomicBool::new(false),
        wakers: Mutex::new([None, None]),
    });
    let watchdog = Watchdog(Arc::downgrade(&state));
    (Watched { inner, state }, watchdog)
}

impl Watchdog {
    /// Cuts the transport once a read has waited `limit` for the peer. Armed after
    /// authentication, so the time a user takes to type a password never counts. Ends with the
    /// transport.
    pub(crate) fn arm(self, limit: Duration) {
        let period = (limit / CHECKS_PER_LIMIT).max(Duration::from_millis(50));
        let state = self.0;
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(period).await;
                let Some(state) = state.upgrade() else { return };
                if state.wait() > limit {
                    tracing::debug!(?limit, "no data from the server: cutting the connection");
                    state.cut();
                    return;
                }
            }
        });
    }
}

impl<T: AsyncRead + Unpin> AsyncRead for Watched<T> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        self.state.check(0, cx)?;
        let polled = Pin::new(&mut self.inner).poll_read(cx, buf);
        match polled {
            Poll::Pending => self.state.start_waiting(),
            Poll::Ready(_) => self.state.stop_waiting(),
        }
        polled
    }
}

impl<T: AsyncWrite + Unpin> AsyncWrite for Watched<T> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        self.state.check(1, cx)?;
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.state.check(1, cx)?;
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[tokio::test(start_paused = true)]
    async fn a_silent_peer_is_cut_after_the_limit() {
        let (ours, mut theirs) = tokio::io::duplex(64);
        let (mut watched, watchdog) = watch(ours);
        watchdog.arm(Duration::from_secs(2));
        theirs.write_all(b"hi").await.unwrap();
        let mut buf = [0u8; 2];
        watched.read_exact(&mut buf).await.unwrap();
        let mut more = [0u8; 1];
        let started = Instant::now();
        let read = watched.read(&mut more).await;
        assert_eq!(read.unwrap_err().kind(), io::ErrorKind::TimedOut);
        assert!(started.elapsed() >= Duration::from_secs(2));
        assert!(watched.write_all(b"x").await.is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn a_talking_peer_is_never_cut() {
        let (ours, mut theirs) = tokio::io::duplex(64);
        let (mut watched, watchdog) = watch(ours);
        watchdog.arm(Duration::from_secs(2));
        for _ in 0..10 {
            tokio::time::sleep(Duration::from_secs(1)).await;
            theirs.write_all(b"k").await.unwrap();
            let mut byte = [0u8; 1];
            watched.read_exact(&mut byte).await.unwrap();
        }
    }

    #[tokio::test(start_paused = true)]
    async fn not_reading_is_not_the_peers_fault() {
        let (ours, mut theirs) = tokio::io::duplex(64);
        let (mut watched, watchdog) = watch(ours);
        watchdog.arm(Duration::from_secs(2));
        theirs.write_all(b"late").await.unwrap();
        // Nobody reads for a long time, as when a channel's reader is slow.
        tokio::time::sleep(Duration::from_secs(30)).await;
        let mut buf = [0u8; 4];
        watched.read_exact(&mut buf).await.unwrap();
        assert_eq!(&buf, b"late");
    }
}
