//! Connecting a host: its jump chain hop by hop, each with its own host key check and login;
//! the proxy only in front of the first hop.

use super::chain;
use super::clock::ConnectClock;
use super::config::client_config;
use super::connection::Connection;
use super::proxy::{self, BoxedTransport};
use super::tcp;
use super::watch::watch;
use crate::agent_forward::{AgentDeps, AgentGrants, ForwardedAgent};
use crate::auth::{AuthContext, authenticate};
use crate::client::{
    ClientHandler, HandshakeOutcome, Hop, HostKeyCheck, RemoteForwards, ServerChannels, SshHandle,
};
use crate::error::connect_error;
use crate::options::SshDeps;
use moorline_api::model::Host;
use moorline_api::store::HostStore;
use moorline_api::{KError, KResult};
use russh::Disconnect;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::oneshot;

/// Idle limit of a connection, in keepalive intervals: a healthy server answers every keepalive.
const IDLE_INTERVALS: u32 = 5;
const IDLE_DIVISOR: u32 = 2;

/// What one connect works with.
pub(crate) struct Establish<'a> {
    pub deps: &'a SshDeps,
    pub grants: &'a Arc<AgentGrants>,
    pub target: &'a Host,
    pub initiator: Option<String>,
    pub clock: ConnectClock,
    /// Called when the last hop starts to authenticate.
    pub on_authenticating: &'a (dyn Fn() + Send + Sync),
}

/// A connected host; `ended` gets a reason once the connection is gone.
pub(crate) struct Established {
    pub connection: Connection,
    pub ended: oneshot::Receiver<String>,
}

struct OpenedHop {
    handle: SshHandle,
    ended: oneshot::Receiver<String>,
    server_version: String,
}

pub(crate) async fn establish(cx: &Establish<'_>) -> KResult<Established> {
    let chain = chain_of(cx.deps.hosts.as_ref(), cx.target).await?;
    let Some((last, jumps)) = chain.split_last() else {
        return Err(KError::Internal("empty jump chain".into()));
    };
    let mut handles: Vec<SshHandle> = Vec::with_capacity(jumps.len());
    for hop in jumps {
        let transport = transport(cx, hop, handles.last()).await?;
        let opened = open_hop(cx, hop, handles.is_empty(), transport, None).await?;
        handles.push(opened.handle);
    }
    let transport = transport(cx, last, handles.last()).await?;
    let channels = ServerChannels {
        forwards: Arc::new(RemoteForwards::default()),
        agent: last.agent_forwarding.then(|| forwarded_agent(cx, last)),
    };
    let opened = open_hop(
        cx,
        last,
        handles.is_empty(),
        transport,
        Some(channels.clone()),
    )
    .await?;
    let connection = Connection::new(
        opened.handle,
        handles,
        opened.server_version,
        channels,
        last,
    );
    Ok(Established {
        connection,
        ended: opened.ended,
    })
}

async fn chain_of(hosts: &dyn HostStore, target: &Host) -> KResult<Vec<Host>> {
    if target.jump_hosts.is_empty() {
        return chain::expand(target, &HashMap::new());
    }
    let all = hosts
        .hosts()
        .await?
        .into_iter()
        .map(|h| (h.id, h))
        .collect();
    chain::expand(target, &all)
}

/// SSH keepalive of `hop`: its own `keepalive_secs` (0 = off) or the default.
fn ssh_keepalive(default: Duration, hop: &Host) -> Option<Duration> {
    match hop.keepalive_secs {
        Some(0) => None,
        Some(secs) => Some(Duration::from_secs(u64::from(secs))),
        None => Some(default),
    }
}

async fn transport(
    cx: &Establish<'_>,
    hop: &Host,
    through: Option<&SshHandle>,
) -> KResult<BoxedTransport> {
    let Some(jump) = through else {
        let keepalive =
            ssh_keepalive(cx.deps.options.keepalive, hop).unwrap_or(cx.deps.options.keepalive);
        return proxy::open(hop, cx.deps.secrets.as_ref(), keepalive).await;
    };
    let channel = jump
        .channel_open_direct_tcpip(hop.address.clone(), u32::from(hop.port), "127.0.0.1", 0)
        .await
        .map_err(|e| {
            let target = tcp::endpoint(&hop.address, hop.port);
            KError::Connection(format!("the jump host cannot reach {target}: {e}"))
        })?;
    Ok(Box::new(channel.into_stream()))
}

async fn open_hop(
    cx: &Establish<'_>,
    hop: &Host,
    direct: bool,
    transport: BoxedTransport,
    channels: Option<ServerChannels>,
) -> KResult<OpenedHop> {
    let last = channels.is_some();
    let keepalive = ssh_keepalive(cx.deps.options.keepalive, hop);
    let (watched, watchdog) = watch(transport);
    let (mut handle, ended, server_version) =
        handshake(cx, hop, direct, keepalive, watched, channels).await?;
    if last {
        (cx.on_authenticating)();
    }
    let auth = AuthContext {
        host: hop,
        identities: cx.deps.identities.as_ref(),
        secrets: cx.deps.secrets.as_ref(),
        interaction: cx.deps.interaction.as_ref(),
        options: &cx.deps.options,
        clock: &cx.clock,
        initiator: cx.initiator.clone(),
    };
    if let Err(error) = authenticate(&mut handle, &auth).await {
        let _already_gone_is_fine = handle.disconnect(Disconnect::ByApplication, "", "en").await;
        return Err(error);
    }
    if let Some(keepalive) = keepalive {
        watchdog.arm(keepalive * IDLE_INTERVALS / IDLE_DIVISOR);
    }
    Ok(OpenedHop {
        handle,
        ended,
        server_version,
    })
}

/// Key exchange and host key check of one hop.
async fn handshake(
    cx: &Establish<'_>,
    hop: &Host,
    direct: bool,
    keepalive: Option<Duration>,
    transport: super::watch::Watched<BoxedTransport>,
    channels: Option<ServerChannels>,
) -> KResult<(SshHandle, oneshot::Receiver<String>, String)> {
    let check = Arc::new(HostKeyCheck {
        known_hosts: Arc::clone(&cx.deps.known_hosts),
        interaction: Arc::clone(&cx.deps.interaction),
        clock: cx.clock.clone(),
    });
    let hop_info = Hop {
        host: hop.id,
        label: hop.label.clone(),
        endpoint: tcp::endpoint(&hop.address, hop.port),
        direct,
        initiator: cx.initiator.clone(),
    };
    let known_types: Vec<String> = check
        .known(&hop_info)
        .await?
        .into_iter()
        .map(|k| k.key_type)
        .collect();
    let config = Arc::new(client_config(keepalive, &known_types));
    let outcome = Arc::new(HandshakeOutcome::default());
    let (ended_tx, ended) = oneshot::channel();
    let handler = ClientHandler::new(hop_info, check, Arc::clone(&outcome), channels, ended_tx);
    let handle = russh::client::connect_stream(config, transport, handler)
        .await
        .map_err(|e| outcome.take_rejection().unwrap_or_else(|| connect_error(e)))?;
    Ok((handle, ended, outcome.server_version()))
}

fn forwarded_agent(cx: &Establish<'_>, host: &Host) -> Arc<ForwardedAgent> {
    let deps = AgentDeps {
        hosts: Arc::clone(&cx.deps.hosts),
        identities: Arc::clone(&cx.deps.identities),
        secrets: Arc::clone(&cx.deps.secrets),
        interaction: Arc::clone(&cx.deps.interaction),
        system: cx.deps.options.system_agent.clone(),
        grants: Arc::clone(cx.grants),
    };
    Arc::new(ForwardedAgent::new(host.id, deps))
}
