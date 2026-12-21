//! Remote forwards of one connection: where incoming `forwarded-tcpip` channels go.

use crate::manager::Hold;
use crate::sync::locked;
use moorline_api::ssh::IncomingForward;
use moorline_api::{KError, KResult};
use std::collections::HashMap;
use std::sync::Mutex;
use tokio::sync::mpsc;

struct Route {
    incoming: mpsc::Sender<IncomingForward>,
    /// A registered forward keeps its session up.
    _hold: Hold,
}

/// `(bind address, bound port)` → the listener that `request_remote_forward` returned. Dropped
/// with the connection, which ends every listener of a lost connection.
#[derive(Default)]
pub(crate) struct RemoteForwards {
    routes: Mutex<HashMap<(String, u32), Route>>,
}

impl RemoteForwards {
    pub(crate) fn add(
        &self,
        address: String,
        port: u32,
        incoming: mpsc::Sender<IncomingForward>,
        hold: Hold,
    ) -> KResult<()> {
        let mut routes = locked(&self.routes);
        if routes.contains_key(&(address.clone(), port)) {
            return Err(KError::Conflict(format!(
                "port {port} is already forwarded"
            )));
        }
        routes.insert(
            (address, port),
            Route {
                incoming,
                _hold: hold,
            },
        );
        Ok(())
    }

    pub(crate) fn remove(&self, address: &str, port: u32) -> bool {
        locked(&self.routes)
            .remove(&(address.to_owned(), port))
            .is_some()
    }

    /// The listener of `address:port`; servers that name the address differently (`localhost`
    /// for `127.0.0.1`) still reach the only forward on that port.
    pub(crate) fn route(&self, address: &str, port: u32) -> Option<mpsc::Sender<IncomingForward>> {
        let routes = locked(&self.routes);
        if let Some(route) = routes.get(&(address.to_owned(), port)) {
            return Some(route.incoming.clone());
        }
        let mut on_port = routes.iter().filter(|((_, p), _)| *p == port);
        match (on_port.next(), on_port.next()) {
            (Some((_, route)), None) => Some(route.incoming.clone()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hold() -> Hold {
        crate::manager::test_hold()
    }

    #[test]
    fn routes_by_address_and_port_then_by_port() {
        let forwards = RemoteForwards::default();
        let (a, _ra) = mpsc::channel(1);
        let (b, _rb) = mpsc::channel(1);
        forwards
            .add("127.0.0.1".into(), 8080, a.clone(), hold())
            .unwrap();
        assert!(forwards.route("127.0.0.1", 8080).is_some());
        assert!(forwards.route("localhost", 8080).is_some());
        assert!(forwards.route("127.0.0.1", 9090).is_none());
        forwards.add("0.0.0.0".into(), 8080, b, hold()).unwrap();
        assert!(forwards.route("localhost", 8080).is_none(), "ambiguous");
        assert!(matches!(
            forwards.add("127.0.0.1".into(), 8080, a, hold()),
            Err(KError::Conflict(_))
        ));
        assert!(forwards.remove("127.0.0.1", 8080));
        assert!(!forwards.remove("127.0.0.1", 8080));
    }
}
