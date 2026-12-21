//! `exec`: one command; output collected and capped; past its timeout the process group is
//! stopped and the call fails with `Timeout`.

use super::output::{Finished, collect};
use super::process::stop_draining;
use crate::channels::await_reply;
use crate::connect::Connection;
use crate::error::session_error;
use bytes::Bytes;
use moorline_api::ssh::{ExecOutput, ExecRequest};
use moorline_api::{KError, KResult};
use russh::client::Msg;
use russh::{ChannelMsg, ChannelReadHalf, ChannelWriteHalf};
use std::convert::Infallible;
use std::time::{Duration, Instant};

/// Output kept per stream when the request sets no cap.
const DEFAULT_OUTPUT_CAP: usize = 64 * 1024 * 1024;
/// Terminal of commands that ask for a pty: no colours, no cursor games.
const PTY_TERM: &str = "dumb";
const PTY_COLUMNS: u32 = 200;
const PTY_ROWS: u32 = 50;

/// A started command: its channel halves and the messages that came with the server's answer.
pub(crate) type Started = (ChannelReadHalf, ChannelWriteHalf<Msg>, Vec<ChannelMsg>);

/// `timeout_secs` counts from the call: the platform probe, opening the channel and the
/// server's answer to `exec` are inside it, not only the command's run.
pub(crate) async fn exec(conn: &Connection, req: &ExecRequest) -> KResult<ExecOutput> {
    let started_at = Instant::now();
    let deadline = req.timeout_secs.map(|secs| {
        (
            secs,
            tokio::time::Instant::now() + Duration::from_secs(secs),
        )
    });
    let starting = async {
        let line = conn
            .command_line(&req.command, req.cwd.as_ref(), &req.env)
            .await?;
        start(conn, line, req.pty).await
    };
    let started = match deadline {
        None => starting.await,
        Some((secs, at)) => tokio::time::timeout_at(at, starting)
            .await
            .unwrap_or(Err(KError::Timeout { secs })),
    };
    let (mut read, write, early) = started?;
    let cap = req.max_output_bytes.unwrap_or(DEFAULT_OUTPUT_CAP);
    let run = async {
        tokio::select! {
            finished = collect(&mut read, early, cap) => finished,
            never = feed(&write, req.stdin.as_deref()) => match never {},
        }
    };
    let finished = match deadline {
        None => run.await,
        Some((secs, at)) => {
            let outcome = tokio::time::timeout_at(at, run).await;
            match outcome {
                Ok(finished) => finished,
                Err(_) => {
                    stop_draining(&write, &mut read).await;
                    return Err(KError::Timeout { secs });
                }
            }
        }
    };
    Ok(output(finished, started_at.elapsed()))
}

/// Opens a session channel and runs `line` in it; a refused exec is `Remote`.
pub(crate) async fn start(conn: &Connection, line: String, pty: bool) -> KResult<Started> {
    let channel = conn
        .handle
        .channel_open_session()
        .await
        .map_err(session_error)?;
    if pty {
        channel
            .request_pty(false, PTY_TERM, PTY_COLUMNS, PTY_ROWS, 0, 0, &[])
            .await
            .map_err(session_error)?;
    }
    channel.exec(true, line).await.map_err(session_error)?;
    let (mut read, write) = channel.split();
    let mut early = Vec::new();
    if !await_reply(&mut read, &mut early).await? {
        let _already_gone_is_fine = write.close().await;
        return Err(KError::Remote(
            "the server refused to run the command".into(),
        ));
    }
    Ok((read, write, early))
}

/// Writes `stdin` and EOF, then waits forever: the output side decides when the command ends.
async fn feed(write: &ChannelWriteHalf<Msg>, stdin: Option<&str>) -> Infallible {
    if let Some(text) = stdin.filter(|t| !t.is_empty())
        && let Err(error) = write
            .data_bytes(Bytes::copy_from_slice(text.as_bytes()))
            .await
    {
        tracing::debug!(%error, "stdin not delivered");
    }
    if let Err(error) = write.eof().await {
        tracing::debug!(%error, "stdin EOF not delivered");
    }
    std::future::pending().await
}

fn output(finished: Finished, elapsed: Duration) -> ExecOutput {
    let (stdout, stdout_cut) = finished.stdout.finish();
    let (stderr, stderr_cut) = finished.stderr.finish();
    ExecOutput {
        exit_code: finished.exit_code,
        signal: finished.signal,
        stdout,
        stderr,
        truncated: stdout_cut || stderr_cut,
        duration_ms: u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX),
    }
}
