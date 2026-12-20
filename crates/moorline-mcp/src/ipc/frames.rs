//! NDJSON framing: one JSON value per line, at most `MAX_FRAME_BYTES` per line.

use futures::{SinkExt, StreamExt};
use moorline_api::ipc::MAX_FRAME_BYTES;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::error::Category;
use std::io;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_util::codec::{FramedRead, FramedWrite, LinesCodec, LinesCodecError};

/// Why a frame could not be read or written. Any of these ends the connection.
#[derive(Debug, thiserror::Error)]
pub(crate) enum FrameError {
    #[error("frame longer than {MAX_FRAME_BYTES} bytes")]
    TooLong,
    /// Says where, never what: serde's own message may quote the frame, which can hold a token.
    #[error("malformed frame ({}, column {})", problem(.0), .0.column())]
    Malformed(#[from] serde_json::Error),
    #[error(transparent)]
    Io(#[from] io::Error),
}

fn problem(error: &serde_json::Error) -> &'static str {
    match error.classify() {
        Category::Io => "unreadable",
        Category::Syntax => "not JSON",
        Category::Data => "unexpected fields or types",
        Category::Eof => "cut short",
    }
}

impl From<LinesCodecError> for FrameError {
    fn from(error: LinesCodecError) -> Self {
        match error {
            LinesCodecError::MaxLineLengthExceeded => FrameError::TooLong,
            LinesCodecError::Io(e) => FrameError::Io(e),
        }
    }
}

/// Reads frames from one side of a connection.
pub(crate) struct FrameReader<R> {
    lines: FramedRead<R, LinesCodec>,
}

impl<R: AsyncRead + Unpin> FrameReader<R> {
    pub(crate) fn new(read: R) -> Self {
        Self {
            lines: FramedRead::new(read, LinesCodec::new_with_max_length(MAX_FRAME_BYTES)),
        }
    }

    /// The next frame; `None` when the peer closed the connection.
    pub(crate) async fn next<T: DeserializeOwned>(&mut self) -> Result<Option<T>, FrameError> {
        match self.lines.next().await {
            None => Ok(None),
            Some(line) => Ok(Some(serde_json::from_str(&line?)?)),
        }
    }
}

/// Writes frames to one side of a connection.
pub(crate) struct FrameWriter<W> {
    lines: FramedWrite<W, LinesCodec>,
}

impl<W: AsyncWrite + Unpin> FrameWriter<W> {
    pub(crate) fn new(write: W) -> Self {
        Self {
            lines: FramedWrite::new(write, LinesCodec::new()),
        }
    }

    /// Sends one frame; a frame over the limit is refused before anything is written.
    pub(crate) async fn send<T: Serialize>(&mut self, frame: &T) -> Result<(), FrameError> {
        let line = serde_json::to_string(frame)?;
        if line.len() > MAX_FRAME_BYTES {
            return Err(FrameError::TooLong);
        }
        self.lines.send(line).await?;
        Ok(())
    }

    /// The underlying writer; every frame sent so far has been flushed to it.
    pub(crate) fn into_inner(self) -> W {
        self.lines.into_inner()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use tokio::io::AsyncWriteExt;

    #[tokio::test]
    async fn frames_round_trip_one_per_line() {
        let (a, b) = tokio::io::duplex(1024);
        let mut writer = FrameWriter::new(a);
        writer
            .send(&json!({"type": "cancel", "id": 1}))
            .await
            .unwrap();
        writer.send(&json!({"text": "two\nlines"})).await.unwrap();
        drop(writer);
        let mut reader = FrameReader::new(b);
        assert_eq!(reader.next::<Value>().await.unwrap().unwrap()["id"], 1);
        assert_eq!(
            reader.next::<Value>().await.unwrap().unwrap()["text"],
            "two\nlines"
        );
        assert!(reader.next::<Value>().await.unwrap().is_none());
    }

    #[tokio::test]
    async fn an_overlong_line_is_an_error_not_a_frame() {
        let (mut a, b) = tokio::io::duplex(64 * 1024);
        let writing = tokio::spawn(async move {
            let chunk = vec![b'x'; 64 * 1024];
            for _ in 0..=(MAX_FRAME_BYTES / chunk.len()) {
                if a.write_all(&chunk).await.is_err() {
                    break;
                }
            }
        });
        let mut reader = FrameReader::new(b);
        assert!(matches!(
            reader.next::<Value>().await,
            Err(FrameError::TooLong)
        ));
        drop(reader);
        writing.await.unwrap();
    }

    #[tokio::test]
    async fn errors_never_quote_the_frame() {
        let (mut a, b) = tokio::io::duplex(1024);
        a.write_all(b"{\"type\":\"hello\",\"protocol\":\"hunter2\"}\n")
            .await
            .unwrap();
        let mut reader = FrameReader::new(b);
        let error = reader
            .next::<moorline_api::ipc::ClientFrame>()
            .await
            .unwrap_err();
        assert!(matches!(error, FrameError::Malformed(_)));
        assert!(!error.to_string().contains("hunter2"), "{error}");
    }

    #[tokio::test]
    async fn garbage_is_malformed_and_big_frames_are_not_sent() {
        let (mut a, b) = tokio::io::duplex(1024);
        a.write_all(b"{not json\n").await.unwrap();
        let mut reader = FrameReader::new(b);
        assert!(matches!(
            reader.next::<Value>().await,
            Err(FrameError::Malformed(_))
        ));
        let mut writer = FrameWriter::new(tokio::io::sink());
        let big = "x".repeat(MAX_FRAME_BYTES);
        assert!(matches!(writer.send(&big).await, Err(FrameError::TooLong)));
    }
}
