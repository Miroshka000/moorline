//! A channel stream that keeps its session up while it is open.

use crate::manager::Hold;
use bytes::{Buf, Bytes};
use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

/// `inner` plus a lease on its session; bytes that arrived before the stream was built are
/// read first.
pub(crate) struct Held<S> {
    inner: S,
    early: Bytes,
    _hold: Hold,
}

impl<S> Held<S> {
    pub(crate) fn new(inner: S, early: Bytes, hold: Hold) -> Self {
        Self {
            inner,
            early,
            _hold: hold,
        }
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for Held<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        if self.early.has_remaining() {
            let n = self.early.len().min(buf.remaining());
            buf.put_slice(&self.early[..n]);
            self.early.advance(n);
            return Poll::Ready(Ok(()));
        }
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Held<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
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

    #[tokio::test]
    async fn early_bytes_come_first() {
        let (ours, mut theirs) = tokio::io::duplex(64);
        let mut held = Held::new(
            ours,
            Bytes::from_static(b"early "),
            crate::manager::test_hold(),
        );
        theirs.write_all(b"late").await.unwrap();
        drop(theirs);
        let mut all = String::new();
        held.read_to_string(&mut all).await.unwrap();
        assert_eq!(all, "early late");
    }
}
