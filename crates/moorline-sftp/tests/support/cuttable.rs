//! A stream whose wire can be cut, like a network that drops: reads end, writes fail; or frozen,
//! like a hung server or a black-holed link: nothing arrives, writes vanish. Only the connection
//! it wraps is affected (other tests sharing the servers keep theirs).

use futures::task::AtomicWaker;
use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

/// Cuts or freezes the stream it was made with.
#[derive(Clone, Default)]
pub struct Cut {
    cut: Arc<AtomicBool>,
    frozen: Arc<AtomicBool>,
    waker: Arc<AtomicWaker>,
}

impl Cut {
    pub fn cut(&self) {
        self.cut.store(true, Ordering::SeqCst);
        self.waker.wake();
    }

    /// From now on nothing is read and every write is swallowed; the stream never ends.
    pub fn freeze(&self) {
        self.frozen.store(true, Ordering::SeqCst);
    }

    fn is_frozen(&self) -> bool {
        self.frozen.load(Ordering::SeqCst)
    }

    pub fn is_cut(&self) -> bool {
        self.cut.load(Ordering::SeqCst)
    }
}

pub struct Cuttable<S> {
    inner: S,
    cut: Cut,
}

impl<S> Cuttable<S> {
    pub fn new(inner: S) -> (Self, Cut) {
        let cut = Cut::default();
        (
            Self {
                inner,
                cut: cut.clone(),
            },
            cut,
        )
    }
}

fn broken() -> io::Error {
    io::Error::new(io::ErrorKind::ConnectionReset, "the test cut the wire")
}

impl<S: AsyncRead + Unpin> AsyncRead for Cuttable<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        self.cut.waker.register(cx.waker());
        if self.cut.is_cut() {
            return Poll::Ready(Err(broken()));
        }
        if self.cut.is_frozen() {
            return Poll::Pending;
        }
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Cuttable<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        if self.cut.is_cut() {
            return Poll::Ready(Err(broken()));
        }
        if self.cut.is_frozen() {
            return Poll::Ready(Ok(buf.len()));
        }
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        if self.cut.is_cut() {
            return Poll::Ready(Err(broken()));
        }
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}
