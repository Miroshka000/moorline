//! The russh client handler of one hop: host key check, server version, channels the server
//! opens (remote forwards and the forwarded agent; nothing else), and the end of the connection.

use super::{HandshakeOutcome, Hop, HostKeyCheck, ServerChannels};
use crate::sync::locked;
use moorline_api::KError;
use moorline_api::ssh::IncomingForward;
use russh::client::{ChannelOpenHandle, DisconnectReason, Handler, Msg, Session};
use russh::keys::PublicKeyOrCertificate;
use russh::{Channel, ChannelOpenFailure};
use std::sync::Arc;
use tokio::sync::oneshot;

pub(crate) struct ClientHandler {
    hop: Hop,
    check: Arc<HostKeyCheck>,
    outcome: Arc<HandshakeOutcome>,
    channels: Option<ServerChannels>,
    /// Told why the connection ended once russh drops the handler.
    ended: Option<oneshot::Sender<String>>,
    end_reason: Option<String>,
}

impl ClientHandler {
    pub(crate) fn new(
        hop: Hop,
        check: Arc<HostKeyCheck>,
        outcome: Arc<HandshakeOutcome>,
        channels: Option<ServerChannels>,
        ended: oneshot::Sender<String>,
    ) -> Self {
        Self {
            hop,
            check,
            outcome,
            channels,
            ended: Some(ended),
            end_reason: None,
        }
    }

    fn forward_target(
        &self,
        address: &str,
        port: u32,
    ) -> Option<tokio::sync::mpsc::Sender<IncomingForward>> {
        self.channels.as_ref()?.forwards.route(address, port)
    }
}

impl Drop for ClientHandler {
    fn drop(&mut self) {
        if let Some(ended) = self.ended.take() {
            let reason = self
                .end_reason
                .take()
                .unwrap_or_else(|| "connection lost".to_owned());
            let _nobody_listens_after_a_close = ended.send(reason);
        }
    }
}

impl Handler for ClientHandler {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        let verdict = match key {
            PublicKeyOrCertificate::PublicKey { key, .. } => {
                self.check.verify(&self.hop, key).await
            }
            // Host certificates are never asked for, so a server must not send one.
            PublicKeyOrCertificate::Certificate(_) => Err(KError::HostKeyRejected {
                host: self.hop.label.clone(),
            }),
        };
        match verdict {
            Ok(()) => Ok(true),
            Err(error) => {
                *locked(&self.outcome.rejection) = Some(error);
                Ok(false)
            }
        }
    }

    async fn kex_done(
        &mut self,
        _shared_secret: Option<&[u8]>,
        _names: &russh::Names,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        let mut version = locked(&self.outcome.server_version);
        if version.is_none() {
            *version = Some(String::from_utf8_lossy(session.remote_sshid()).into_owned());
        }
        Ok(())
    }

    async fn server_channel_open_forwarded_tcpip(
        &mut self,
        channel: Channel<Msg>,
        connected_address: &str,
        connected_port: u32,
        originator_address: &str,
        originator_port: u32,
        reply: ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        let permit = self
            .forward_target(connected_address, connected_port)
            .and_then(|sender| sender.try_reserve_owned().ok());
        let Some(permit) = permit else {
            reply.reject(ChannelOpenFailure::ConnectFailed).await;
            return Ok(());
        };
        reply.accept().await;
        permit.send(IncomingForward {
            originator: originator_address.to_owned(),
            originator_port: u16::try_from(originator_port).unwrap_or(0),
            io: Box::pin(channel.into_stream()),
        });
        Ok(())
    }

    async fn server_channel_open_agent_forward(
        &mut self,
        channel: Channel<Msg>,
        reply: ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        // Only after a shell of ours asked for the agent: never on a server's own initiative.
        let agent = self.channels.as_ref().and_then(|c| c.agent.clone());
        let Some(agent) = agent.filter(|agent| agent.requested()) else {
            reply
                .reject(ChannelOpenFailure::AdministrativelyProhibited)
                .await;
            return Ok(());
        };
        reply.accept().await;
        tokio::spawn(async move { agent.serve(channel.into_stream()).await });
        Ok(())
    }

    async fn server_channel_open_session(
        &mut self,
        _channel: Channel<Msg>,
        reply: ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        reply
            .reject(ChannelOpenFailure::AdministrativelyProhibited)
            .await;
        Ok(())
    }

    async fn server_channel_open_direct_tcpip(
        &mut self,
        _channel: Channel<Msg>,
        _host_to_connect: &str,
        _port_to_connect: u32,
        _originator_address: &str,
        _originator_port: u32,
        reply: ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        reply
            .reject(ChannelOpenFailure::AdministrativelyProhibited)
            .await;
        Ok(())
    }

    async fn server_channel_open_direct_streamlocal(
        &mut self,
        _channel: Channel<Msg>,
        _socket_path: &str,
        reply: ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        reply
            .reject(ChannelOpenFailure::AdministrativelyProhibited)
            .await;
        Ok(())
    }

    async fn server_channel_open_forwarded_streamlocal(
        &mut self,
        _channel: Channel<Msg>,
        _socket_path: &str,
        reply: ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        reply
            .reject(ChannelOpenFailure::AdministrativelyProhibited)
            .await;
        Ok(())
    }

    async fn server_channel_open_x11(
        &mut self,
        _channel: Channel<Msg>,
        _originator_address: &str,
        _originator_port: u32,
        reply: ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        reply
            .reject(ChannelOpenFailure::AdministrativelyProhibited)
            .await;
        Ok(())
    }

    async fn disconnected(
        &mut self,
        reason: DisconnectReason<Self::Error>,
    ) -> Result<(), Self::Error> {
        match reason {
            DisconnectReason::ReceivedDisconnect(info) => {
                self.end_reason = Some(format!(
                    "the server closed the connection: {}",
                    info.message
                ));
                Ok(())
            }
            DisconnectReason::Error(error) => {
                self.end_reason = Some(error.to_string());
                Err(error)
            }
        }
    }
}
