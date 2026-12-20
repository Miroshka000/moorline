//! A local TCP relay in front of a testenv server, to drop our own connections (cleanly or
//! silently) without touching anyone else's sessions on the shared servers.

use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    /// Close both sides.
    Cut,
    /// Stop passing bytes but keep both sockets open: a NAT or Wi-Fi drop.
    Silence,
}

/// Connections made before a fault get it; later ones pass bytes again.
pub struct Relay {
    pub port: u16,
    faults: watch::Sender<(u64, Fault)>,
}

impl Relay {
    pub async fn start(target_host: &str, target_port: u16) -> Relay {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let (faults, _) = watch::channel((0, Fault::Cut));
        let control = faults.clone();
        let target = (target_host.to_owned(), target_port);
        tokio::spawn(async move {
            while let Ok((client, _)) = listener.accept().await {
                let born = control.borrow().0;
                tokio::spawn(relay(client, target.clone(), control.subscribe(), born));
            }
        });
        Relay { port, faults }
    }

    /// Closes every connection open now.
    pub fn cut(&self) {
        self.faults.send_modify(|(generation, fault)| {
            *generation += 1;
            *fault = Fault::Cut;
        });
    }

    /// Every connection open now stops passing bytes, without closing.
    pub fn silence(&self) {
        self.faults.send_modify(|(generation, fault)| {
            *generation += 1;
            *fault = Fault::Silence;
        });
    }
}

async fn relay(
    mut client: TcpStream,
    target: (String, u16),
    mut faults: watch::Receiver<(u64, Fault)>,
    born: u64,
) {
    let Ok(mut server) = TcpStream::connect((target.0.as_str(), target.1)).await else {
        return;
    };
    let silent = tokio::select! {
        _ = tokio::io::copy_bidirectional(&mut client, &mut server) => false,
        fault = faults.wait_for(|(generation, _)| *generation > born) => {
            fault.map(|f| f.1 == Fault::Silence).unwrap_or(false)
        }
    };
    if silent {
        // Keep both sockets open and quiet for the rest of the test.
        std::future::pending::<()>().await;
    }
}
