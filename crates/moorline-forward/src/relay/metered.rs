use super::{Direction, Traffic};
use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

/// Counts what is read from `io` as traffic in one direction; writes pass through. Wrapping
/// both ends of a relay this way counts every byte once, as it leaves its source.
pub(super) struct Metered<T> {
    io: T,
    traffic: Arc<Traffic>,
    direction: Direction,
}

impl<T> Metered<T> {
    pub(super) fn new(io: T, traffic: Arc<Traffic>, direction: Direction) -> Self {
        Self {
            io,
            traffic,
            direction,
        }
    }
}

impl<T: AsyncRead + Unpin> AsyncRead for Metered<T> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let before = buf.filled().len();
        let polled = Pin::new(&mut self.io).poll_read(cx, buf);
        if let Poll::Ready(Ok(())) = polled {
            let read = buf.filled().len().saturating_sub(before);
            self.traffic
                .add(self.direction, u64::try_from(read).unwrap_or(u64::MAX));
        }
        polled
    }
}

impl<T: AsyncWrite + Unpin> AsyncWrite for Metered<T> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.io).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.io).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.io).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[tokio::test]
    async fn reads_are_counted_and_writes_pass_through() {
        let traffic = Arc::new(Traffic::default());
        let (near, mut far) = tokio::io::duplex(64);
        let mut metered = Metered::new(near, Arc::clone(&traffic), Direction::In);
        far.write_all(b"hello").await.unwrap();
        let mut buf = [0u8; 5];
        metered.read_exact(&mut buf).await.unwrap();
        metered.write_all(b"ok").await.unwrap();
        let mut echoed = [0u8; 2];
        far.read_exact(&mut echoed).await.unwrap();
        assert_eq!((&buf, &echoed), (b"hello", b"ok"));
        assert_eq!((traffic.bytes_in(), traffic.bytes_out()), (5, 0));
    }
}
