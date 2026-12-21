//! A TCP relay in front of a server whose connections a test can cut: reconnects are tested
//! without dropping other tests' sessions on the shared servers.

use std::sync::{Arc, Mutex, PoisonError};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

type Connections = Arc<Mutex<Vec<JoinHandle<()>>>>;

pub struct Relay {
    /// Port on `127.0.0.1` that leads to the target.
    pub port: u16,
    connections: Connections,
    accept: JoinHandle<()>,
}

impl Relay {
    pub async fn start(target_host: &str, target_port: u16) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let port = listener.local_addr().expect("address").port();
        let connections = Connections::default();
        let target = (target_host.to_owned(), target_port);
        let accept = tokio::spawn(accept(listener, target, Arc::clone(&connections)));
        Self {
            port,
            connections,
            accept,
        }
    }

    /// Drops every connection made so far, like a network that went away; new connections
    /// still go through.
    pub fn cut(&self) {
        let cut: Vec<_> = self
            .connections
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .drain(..)
            .collect();
        for connection in cut {
            connection.abort();
        }
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        self.accept.abort();
        self.cut();
    }
}

async fn accept(listener: TcpListener, target: (String, u16), connections: Connections) {
    while let Ok((mut inbound, _)) = listener.accept().await {
        let target = target.clone();
        let piping = tokio::spawn(async move {
            if let Ok(mut outbound) = TcpStream::connect((target.0.as_str(), target.1)).await {
                // Ends when either side closes or the relay cuts it.
                let _bytes = tokio::io::copy_bidirectional(&mut inbound, &mut outbound).await;
            }
        });
        connections
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(piping);
    }
}
