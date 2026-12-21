//! `exec_stream`: a long command with live stdin, stdout and stderr.

use super::output::exit_code;
use super::process::SshProcess;
use super::run::start;
use crate::channels::Incoming;
use crate::connect::Connection;
use crate::manager::Hold;
use moorline_api::KResult;
use moorline_api::ssh::ExecStream;
use russh::{ChannelMsg, ChannelReadHalf};
use std::collections::BTreeMap;
use std::sync::Arc;
use tokio::io::{AsyncWriteExt, DuplexStream};
use tokio::sync::{oneshot, watch};

/// Bytes buffered per output stream before the server waits for the reader.
const PIPE_BYTES: usize = 256 * 1024;

pub(crate) async fn exec_stream(
    conn: &Connection,
    command: &str,
    pty: bool,
    hold: Hold,
) -> KResult<ExecStream> {
    let line = conn.command_line(command, None, &BTreeMap::new()).await?;
    let (read, write, early) = start(conn, line, pty).await?;
    let (stdout_pipe, stdout) = tokio::io::duplex(PIPE_BYTES);
    let (stderr_pipe, stderr) = tokio::io::duplex(PIPE_BYTES);
    let (exit_tx, exit) = oneshot::channel();
    let (ended_tx, ended) = watch::channel(false);
    let write = Arc::new(write);
    let stdin = write.make_writer();
    let pipes = Pipes {
        stdout: Some(stdout_pipe),
        stderr: Some(stderr_pipe),
    };
    tokio::spawn(pump(read, early, pipes, exit_tx, ended_tx, hold));
    Ok(ExecStream {
        stdin: Box::pin(stdin),
        stdout: Box::pin(stdout),
        stderr: Box::pin(stderr),
        exit,
        process: Arc::new(SshProcess { write, ended }),
    })
}

/// Our ends of the output pipes; a pipe whose reader is gone is dropped and its data with it.
struct Pipes {
    stdout: Option<DuplexStream>,
    stderr: Option<DuplexStream>,
}

async fn write_to(pipe: &mut Option<DuplexStream>, data: &[u8]) {
    if let Some(stream) = pipe
        && stream.write_all(data).await.is_err()
    {
        *pipe = None;
    }
}

async fn pump(
    mut read: ChannelReadHalf,
    early: Vec<ChannelMsg>,
    mut pipes: Pipes,
    exit: oneshot::Sender<Option<i32>>,
    ended: watch::Sender<bool>,
    _hold: Hold,
) {
    let mut status = None;
    let mut early = early.into_iter();
    loop {
        let message = match early.next() {
            Some(message) => message,
            None => match read.next().await {
                Some(message) => message,
                None => break,
            },
        };
        match message {
            ChannelMsg::Data { data } => write_to(&mut pipes.stdout, &data).await,
            ChannelMsg::ExtendedData { data, ext: 1 } => write_to(&mut pipes.stderr, &data).await,
            ChannelMsg::Eof => {
                pipes.stdout = None;
                pipes.stderr = None;
            }
            ChannelMsg::ExitStatus { exit_status } => status = Some(exit_code(exit_status)),
            ChannelMsg::Close => break,
            _ => {}
        }
    }
    drop(pipes);
    let _nobody_waits_for_the_exit = exit.send(status);
    let _nobody_kills = ended.send(true);
}
