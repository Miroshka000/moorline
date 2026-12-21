use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

/// Which way bytes went, seen from this machine: `In` came from the server, `Out` went to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Direction {
    In,
    Out,
}

/// Live counters of one forward: open connections and bytes each way.
#[derive(Debug, Default)]
pub(crate) struct Traffic {
    active: AtomicU32,
    bytes_in: AtomicU64,
    bytes_out: AtomicU64,
}

impl Traffic {
    pub(crate) fn active_connections(&self) -> u32 {
        self.active.load(Ordering::Relaxed)
    }

    pub(crate) fn bytes_in(&self) -> u64 {
        self.bytes_in.load(Ordering::Relaxed)
    }

    pub(crate) fn bytes_out(&self) -> u64 {
        self.bytes_out.load(Ordering::Relaxed)
    }

    pub(crate) fn add(&self, direction: Direction, bytes: u64) {
        let counter = match direction {
            Direction::In => &self.bytes_in,
            Direction::Out => &self.bytes_out,
        };
        counter.fetch_add(bytes, Ordering::Relaxed);
    }

    /// Counts one connection as open until the returned guard is dropped.
    pub(crate) fn open_connection(self: &Arc<Self>) -> OpenConnection {
        self.active.fetch_add(1, Ordering::Relaxed);
        OpenConnection(Arc::clone(self))
    }
}

/// One open connection in [`Traffic::active_connections`]; also when its task is aborted.
pub(crate) struct OpenConnection(Arc<Traffic>);

impl Drop for OpenConnection {
    fn drop(&mut self) {
        self.0.active.fetch_sub(1, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_connections_while_their_guards_live() {
        let traffic = Arc::new(Traffic::default());
        let first = traffic.open_connection();
        let second = traffic.open_connection();
        assert_eq!(traffic.active_connections(), 2);
        drop(first);
        assert_eq!(traffic.active_connections(), 1);
        drop(second);
        assert_eq!(traffic.active_connections(), 0);
    }

    #[test]
    fn bytes_add_up_per_direction() {
        let traffic = Traffic::default();
        traffic.add(Direction::In, 10);
        traffic.add(Direction::In, 5);
        traffic.add(Direction::Out, 7);
        assert_eq!((traffic.bytes_in(), traffic.bytes_out()), (15, 7));
    }
}
