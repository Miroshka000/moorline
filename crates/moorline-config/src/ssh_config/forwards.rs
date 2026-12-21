use moorline_api::forward::{ForwardKind, ForwardSpec};
use moorline_api::ids::HostId;
use ssh2_config::{ForwardDestination, ForwardListen, HostParams};

/// Bind address `ssh` uses when a forward names only a port (loopback).
const LOOPBACK: &str = "localhost";
/// Bind address of `GatewayPorts yes`, `*` and an empty address: every interface.
const ANY: &str = "0.0.0.0";

/// The saved forwards of a host from its `LocalForward`, `RemoteForward` and `DynamicForward`,
/// started with the host like `ssh` does. What a `ForwardSpec` cannot express (Unix sockets, a
/// SOCKS `RemoteForward`) becomes a warning.
pub(super) fn host_forwards(
    host: HostId,
    label: &str,
    params: &HostParams,
    warnings: &mut Vec<String>,
) -> Vec<ForwardSpec> {
    if params.clear_all_forwardings == Some(true) {
        return Vec::new();
    }
    let mut specs = Vec::new();
    for (directive, value, kind) in directives(params) {
        match kind {
            Some(kind) => specs.push(saved(host, kind)),
            None => warnings.push(format!(
                "host `{label}`: `{directive} {value}` is not imported (Unix sockets and a \
                 RemoteForward without a destination are not supported)"
            )),
        }
    }
    specs
}

/// Every forward directive of `params`: its keyword, its value as written, and what it becomes
/// (`None` for what a `ForwardSpec` cannot express).
fn directives(params: &HostParams) -> Vec<(&'static str, String, Option<ForwardKind>)> {
    let local_bind = if params.gateway_ports == Some(true) {
        ANY
    } else {
        LOOPBACK
    };
    let locals = params
        .local_forward
        .iter()
        .map(|f| ("LocalForward", f.to_string(), local(f, local_bind)));
    let remotes = params
        .remote_forward
        .iter()
        .map(|f| ("RemoteForward", f.to_string(), remote(f)));
    let dynamics = params
        .dynamic_forward
        .iter()
        .map(|l| ("DynamicForward", l.to_string(), dynamic(l, local_bind)));
    locals.chain(remotes).chain(dynamics).collect()
}

fn saved(host: HostId, kind: ForwardKind) -> ForwardSpec {
    ForwardSpec {
        host,
        kind,
        auto_start: true,
        label: None,
        created_by: None,
        expires_at: None,
    }
}

/// `(bind address, port)`; `None` for a Unix socket.
fn bind(listen: &ForwardListen, default: &str) -> Option<(String, u16)> {
    match listen {
        ForwardListen::Port(port) => Some((default.to_owned(), *port)),
        ForwardListen::Host { host, port } if host.is_empty() || host == "*" => {
            Some((ANY.to_owned(), *port))
        }
        ForwardListen::Host { host, port } => Some((host.clone(), *port)),
        ForwardListen::UnixSocket(_) => None,
    }
}

fn target(destination: &ForwardDestination) -> Option<(String, u16)> {
    match destination {
        ForwardDestination::Host { host, port } => Some((host.clone(), *port)),
        ForwardDestination::UnixSocket(_) => None,
    }
}

fn local(forward: &ssh2_config::LocalForward, default_bind: &str) -> Option<ForwardKind> {
    let (bind_addr, bind_port) = bind(&forward.listen, default_bind)?;
    let (target_host, target_port) = target(&forward.destination)?;
    Some(ForwardKind::Local {
        bind_addr,
        bind_port,
        target_host,
        target_port,
    })
}

/// The server binds a bare port on its loopback unless its own `GatewayPorts` says otherwise.
fn remote(forward: &ssh2_config::RemoteForward) -> Option<ForwardKind> {
    let (bind_addr, bind_port) = bind(&forward.listen, LOOPBACK)?;
    let (target_host, target_port) = target(forward.destination.as_ref()?)?;
    Some(ForwardKind::Remote {
        bind_addr,
        bind_port,
        target_host,
        target_port,
    })
}

fn dynamic(listen: &ForwardListen, default_bind: &str) -> Option<ForwardKind> {
    let (bind_addr, bind_port) = bind(listen, default_bind)?;
    Some(ForwardKind::Dynamic {
        bind_addr,
        bind_port,
    })
}

/// `ssh_config` wording of a forward, for warnings.
pub(super) fn describe(kind: &ForwardKind) -> String {
    match kind {
        ForwardKind::Local {
            bind_addr,
            bind_port,
            target_host,
            target_port,
        } => format!("LocalForward {bind_addr}:{bind_port} {target_host}:{target_port}"),
        ForwardKind::Remote {
            bind_addr,
            bind_port,
            target_host,
            target_port,
        } => format!("RemoteForward {bind_addr}:{bind_port} {target_host}:{target_port}"),
        ForwardKind::Dynamic {
            bind_addr,
            bind_port,
        } => format!("DynamicForward {bind_addr}:{bind_port}"),
    }
}
