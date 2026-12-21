//! Forwards as the window opens them, and where they listen.

use moorline_api::core::Core;
use moorline_api::forward::{ForwardKind, ForwardSpec, ForwardState};
use moorline_api::ids::{ForwardId, HostId};

/// `-L 127.0.0.1:<any>:target_host:target_port` on `host`, opened by the user.
pub fn local(host: HostId, target_host: &str, target_port: u16) -> ForwardSpec {
    spec(
        host,
        ForwardKind::Local {
            bind_addr: "127.0.0.1".into(),
            bind_port: 0,
            target_host: target_host.into(),
            target_port,
        },
    )
}

/// `-R 127.0.0.1:<any>` on `host`'s side, leading to `127.0.0.1:target_port` on this machine.
pub fn remote(host: HostId, target_port: u16) -> ForwardSpec {
    spec(
        host,
        ForwardKind::Remote {
            bind_addr: "127.0.0.1".into(),
            bind_port: 0,
            target_host: "127.0.0.1".into(),
            target_port,
        },
    )
}

/// `-D 127.0.0.1:<any>` through `host`.
pub fn dynamic(host: HostId) -> ForwardSpec {
    spec(
        host,
        ForwardKind::Dynamic {
            bind_addr: "127.0.0.1".into(),
            bind_port: 0,
        },
    )
}

fn spec(host: HostId, kind: ForwardKind) -> ForwardSpec {
    ForwardSpec {
        host,
        kind,
        auto_start: false,
        label: Some("i1".into()),
        created_by: None,
        expires_at: None,
    }
}

/// The port forward `id` listens on (on this machine, or on the server for `-R`).
pub fn bound_port(core: &Core, id: ForwardId) -> u16 {
    let info = core.forwards.list().into_iter().find(|f| f.id == id);
    match info.map(|f| f.state) {
        Some(ForwardState::Listening { bound_port }) => bound_port,
        other => panic!("forward {id} is not listening: {other:?}"),
    }
}
