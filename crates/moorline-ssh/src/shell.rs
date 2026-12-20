//! Interactive shells: a pty, the host's `env` as SSH `env` requests, the forwarded agent when
//! the host has it, and the host's startup command typed in once the shell is up.

use crate::channels::{Incoming, await_reply};
use crate::connect::Connection;
use crate::error::session_error;
use crate::exec::{Started, exit_code};
use crate::manager::Hold;
use crate::sync::publish;
use bytes::Bytes;
use moorline_api::event::CoreEvent;
use moorline_api::ids::{SessionId, ShellId};
use moorline_api::ssh::{PtyRequest, ShellHandle, ShellInput};
use moorline_api::{KError, KResult};
use russh::client::Msg;
use russh::{ChannelMsg, ChannelReadHalf, ChannelWriteHalf, Pty};
use tokio::sync::{broadcast, mpsc, oneshot, watch};

/// Input chunks queued before the terminal view waits.
const INPUT_QUEUE: usize = 256;
/// Output chunks queued before the server waits for the terminal view.
const OUTPUT_QUEUE: usize = 1024;
/// Backspace sends DEL, as in xterm; the kernel edits UTF-8 lines by character.
const TERMINAL_MODES: &[(Pty, u32)] = &[(Pty::VERASE, 0x7f), (Pty::IUTF8, 1)];

pub(crate) async fn open_shell(
    conn: &Connection,
    session: SessionId,
    pty: PtyRequest,
    events: broadcast::Sender<CoreEvent>,
    hold: Hold,
) -> KResult<ShellHandle> {
    let (read, write, early) = start(conn, &pty).await?;
    let startup = conn
        .startup_command
        .as_deref()
        .map(|command| ShellInput::Data(Bytes::from(format!("{command}\n"))));
    let id = ShellId::new();
    let (input, input_rx) = mpsc::channel(INPUT_QUEUE);
    let (output_tx, output) = mpsc::channel(OUTPUT_QUEUE);
    let (exit_tx, exit) = oneshot::channel();
    tokio::spawn(async move {
        let (done_tx, done) = watch::channel(false);
        let ((), status) = tokio::join!(
            forward_input(write, startup, input_rx, done),
            forward_output(read, early, output_tx, done_tx)
        );
        let _nobody_waits = exit_tx.send(status);
        publish(
            &events,
            CoreEvent::ShellClosed {
                shell: id,
                exit_status: status,
            },
        );
        drop(hold);
    });
    Ok(ShellHandle {
        id,
        session: Some(session),
        input,
        output,
        exit,
    })
}

/// Requests agent forwarding, env, the pty and the shell, and waits for both answers.
async fn start(conn: &Connection, pty: &PtyRequest) -> KResult<Started> {
    let channel = conn
        .handle
        .channel_open_session()
        .await
        .map_err(session_error)?;
    if let Some(agent) = &conn.agent {
        agent.request();
        channel.agent_forward(false).await.map_err(session_error)?;
    }
    let host_env = conn.shell_env.iter().map(|(name, value)| (name, value));
    for (name, value) in host_env.chain(pty.env.iter()) {
        channel
            .set_env(false, name.clone(), value.clone())
            .await
            .map_err(session_error)?;
    }
    let size = (
        u32::from(pty.cols),
        u32::from(pty.rows),
        u32::from(pty.pixel_width),
        u32::from(pty.pixel_height),
    );
    channel
        .request_pty(
            true,
            &pty.term,
            size.0,
            size.1,
            size.2,
            size.3,
            TERMINAL_MODES,
        )
        .await
        .map_err(session_error)?;
    channel.request_shell(true).await.map_err(session_error)?;
    let (mut read, write) = channel.split();
    let mut early = Vec::new();
    let pty_granted = await_reply(&mut read, &mut early).await?;
    let shell_granted = await_reply(&mut read, &mut early).await?;
    if !(pty_granted && shell_granted) {
        let _already_gone_is_fine = write.close().await;
        return Err(KError::Remote(
            "the server refused to open a terminal".into(),
        ));
    }
    Ok((read, write, early))
}

/// Sends `first` (the startup command), then the view's input, until the shell is gone.
async fn forward_input(
    write: ChannelWriteHalf<Msg>,
    mut first: Option<ShellInput>,
    mut input: mpsc::Receiver<ShellInput>,
    mut done: watch::Receiver<bool>,
) {
    loop {
        let next = match first.take() {
            Some(startup) => Some(startup),
            None => tokio::select! {
                next = input.recv() => next,
                _ = done.wait_for(|done| *done) => return,
            },
        };
        let Some(next) = next else {
            // The view let go of the shell: close it.
            let _already_gone_is_fine = write.close().await;
            return;
        };
        let sent = tokio::select! {
            sent = send(&write, next) => sent,
            _ = done.wait_for(|done| *done) => return,
        };
        if sent.is_err() {
            return;
        }
    }
}

async fn send(write: &ChannelWriteHalf<Msg>, input: ShellInput) -> Result<(), russh::Error> {
    match input {
        ShellInput::Data(bytes) => write.data_bytes(bytes).await,
        ShellInput::Resize {
            cols,
            rows,
            pixel_width,
            pixel_height,
        } => {
            write
                .window_change(
                    u32::from(cols),
                    u32::from(rows),
                    u32::from(pixel_width),
                    u32::from(pixel_height),
                )
                .await
        }
        ShellInput::Eof => write.eof().await,
    }
}

/// Passes output on until the channel closes; the exit status, if the shell sent one.
async fn forward_output(
    mut read: ChannelReadHalf,
    early: Vec<ChannelMsg>,
    output: mpsc::Sender<Bytes>,
    done: watch::Sender<bool>,
) -> Option<i32> {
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
            ChannelMsg::Data { data } | ChannelMsg::ExtendedData { data, .. } => {
                // A closed view drops the output; the shell keeps running until it is closed.
                let _view_closed = output.send(data).await;
            }
            ChannelMsg::ExitStatus { exit_status } => status = Some(exit_code(exit_status)),
            ChannelMsg::Close => break,
            _ => {}
        }
    }
    let _input_already_gone = done.send(true);
    status
}
