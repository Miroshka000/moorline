//! Stopping a remote command. sshd starts every command as a session leader, and the SSH
//! `signal` request makes it `killpg` that session's process group, so TERM and KILL reach the
//! command and everything it started, not just the login shell.
//!
//! Limitation: a server that ignores `signal` (OpenSSH before 7.9, some Dropbear builds) only
//! sees the channel close. Without a pty nothing tells the command, so one that neither reads
//! nor writes (`sleep 600`) keeps running there. There is no second way in: finding the
//! process group would need another `exec`, which a forced command (the accounts that most
//! often sit behind such servers) does not run either.

use crate::channels::Incoming;
use async_trait::async_trait;
use moorline_api::KResult;
use moorline_api::ssh::RemoteProcess;
use russh::client::Msg;
use russh::{ChannelMsg, ChannelReadHalf, ChannelWriteHalf, Sig};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::watch;

/// How long each signal gets before the next, stronger one.
pub(crate) const KILL_GRACE: Duration = Duration::from_secs(2);

/// TERM, then KILL, then closing the channel, until `ended` turns true.
async fn stop(write: &ChannelWriteHalf<Msg>, ended: &mut watch::Receiver<bool>) {
    for signal in [Sig::TERM, Sig::KILL] {
        if *ended.borrow() || write.signal(signal).await.is_err() {
            return;
        }
        let waited = tokio::time::timeout(KILL_GRACE, ended.wait_for(|done| *done)).await;
        if matches!(waited, Ok(Ok(_))) {
            return;
        }
    }
    let _already_gone_is_fine = write.close().await;
}

/// Stops the command of an `exec` whose output nobody reads any more, draining the channel.
pub(crate) async fn stop_draining(write: &ChannelWriteHalf<Msg>, read: &mut ChannelReadHalf) {
    let (ended_tx, mut ended) = watch::channel(false);
    let drain = async {
        while let Some(message) = read.next().await {
            if matches!(message, ChannelMsg::Close) {
                break;
            }
        }
        let _nobody_waits = ended_tx.send(true);
        std::future::pending::<()>().await;
    };
    tokio::select! {
        () = drain => {}
        () = stop(write, &mut ended) => {}
    }
}

/// [`RemoteProcess`] of an `exec_stream`; `ended` turns true when its channel closes.
pub(crate) struct SshProcess {
    pub write: Arc<ChannelWriteHalf<Msg>>,
    pub ended: watch::Receiver<bool>,
}

#[async_trait]
impl RemoteProcess for SshProcess {
    async fn kill(&self) -> KResult<()> {
        let mut ended = self.ended.clone();
        stop(&self.write, &mut ended).await;
        Ok(())
    }
}
