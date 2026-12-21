//! Remote forwards of one connection: where incoming `forwarded-tcpip` channels go.

use crate::manager::Hold;
use crate::sync::locked;
use moorline_api::ssh::IncomingForward;
use moorline_api::{KError, KResult};
use std::collections::HashMap;
use std::sync::Mutex;
use tokio::sync::{mpsc, oneshot};

struct Route {
    incoming: mpsc::Sender<IncomingForward>,
    /// A registered forward keeps its session up.
    _hold: Hold,
    /// Dropped with the route: tells the task that watches the listener to stop.
    _gone: oneshot::Sender<()>,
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
    ) -> KResult<oneshot::Receiver<()>> {
        let mut routes = locked(&self.routes);
        if routes.contains_key(&(address.clone(), port)) {
            return Err(KError::Conflict(format!(
                "port {port} is already forwarded"
            )));
        }
        let (gone, removed) = oneshot::channel();
        routes.insert(
            (address, port),
            Route {
                incoming,
                _hold: hold,
                _gone: gone,
            },
        );
        Ok(removed)
    }

    pub(crate) fn remove(&self, address: &str, port: u32) -> bool {
        locked(&self.routes)
            .remove(&(address.to_owned(), port))
            .is_some()
    }

    /// Removes the route of `address:port` if its listener was dropped; a newer route on the
    /// same port stays.
    pub(crate) fn remove_abandoned(&self, address: &str, port: u32) -> bool {
        let mut routes = locked(&self.routes);
        let key = (address.to_owned(), port);
        let abandoned = routes
            .get(&key)
            .is_some_and(|route| route.incoming.is_closed());
        abandoned && routes.remove(&key).is_some()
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

    #[tokio::test]
    async fn only_routes_whose_listener_is_gone_are_abandoned() {
        let forwards = RemoteForwards::default();
        let (sender, listener) = mpsc::channel(1);
        let mut removed = forwards
            .add("127.0.0.1".into(), 8080, sender, hold())
            .unwrap();
        assert!(
            !forwards.remove_abandoned("127.0.0.1", 8080),
            "still listened to"
        );
        drop(listener);
        assert!(forwards.remove_abandoned("127.0.0.1", 8080));
        assert!(forwards.route("127.0.0.1", 8080).is_none());
        let heard = removed.try_recv();
        assert!(
            matches!(heard, Err(oneshot::error::TryRecvError::Closed)),
            "the watcher hears that the route is gone"
        );
    }
}
