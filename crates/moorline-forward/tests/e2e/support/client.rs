//! One russh connection of the test session manager: host key check against the testenv's
//! fixed keys, login with the test key, and the routing of `forwarded-tcpip` channels.

use moorline_api::model::Host;
use moorline_api::ssh::IncomingForward;
use moorline_api::{KError, KResult};
use moorline_testkit::env::{Server, TestEnv};
use russh::client::{self, ChannelOpenHandle, Handle, Msg};
use russh::keys::{Algorithm, HashAlg, PrivateKey, PrivateKeyWithHashAlg, PublicKeyOrCertificate};
use russh::{Channel, ChannelOpenFailure, Preferred};
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;

/// Remote forwards of one session by the port the server listens on.
#[derive(Clone, Default)]
pub struct Routes(Arc<Mutex<HashMap<u16, mpsc::Sender<IncomingForward>>>>);

impl Routes {
    pub fn insert(&self, port: u16, route: mpsc::Sender<IncomingForward>) {
        self.0.lock().unwrap().insert(port, route);
    }

    pub fn remove(&self, port: u16) {
        self.0.lock().unwrap().remove(&port);
    }

    /// The connection dropped: every listener of it is gone, their streams end.
    pub fn clear(&self) {
        self.0.lock().unwrap().clear();
    }

    fn get(&self, port: u16) -> Option<mpsc::Sender<IncomingForward>> {
        self.0.lock().unwrap().get(&port).cloned()
    }
}

pub struct Client {
    /// `SHA256:` fingerprint of the server's ed25519 host key.
    expected_key: String,
    routes: Routes,
}

impl client::Handler for Client {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        Ok(match key {
            PublicKeyOrCertificate::PublicKey { key, .. } => {
                key.fingerprint(HashAlg::Sha256).to_string() == self.expected_key
            }
            PublicKeyOrCertificate::Certificate(_) => false,
        })
    }

    async fn server_channel_open_forwarded_tcpip(
        &mut self,
        channel: Channel<Msg>,
        _connected_address: &str,
        connected_port: u32,
        originator_address: &str,
        originator_port: u32,
        reply: ChannelOpenHandle,
        _session: &mut client::Session,
    ) -> Result<(), Self::Error> {
        let route = u16::try_from(connected_port)
            .ok()
            .and_then(|port| self.routes.get(port));
        let Some(route) = route else {
            reply
                .reject(ChannelOpenFailure::AdministrativelyProhibited)
                .await;
            return Ok(());
        };
        reply.accept().await;
        let incoming = IncomingForward {
            originator: originator_address.to_owned(),
            originator_port: u16::try_from(originator_port).unwrap_or(0),
            io: Box::pin(channel.into_stream()),
        };
        // A full queue drops this connection instead of stalling the whole session.
        let _dropped_when_full = route.try_send(incoming);
        Ok(())
    }
}

const HOST_KEY_ALGORITHMS: &[Algorithm] = &[Algorithm::Ed25519];

/// Connects to `host` (one of the testenv servers, by its published port) and logs in.
pub async fn dial(
    env: &TestEnv,
    host: &Host,
    key: &Arc<PrivateKey>,
    routes: Routes,
) -> KResult<Handle<Client>> {
    let server = Server::ALL
        .into_iter()
        .find(|server| env.port(*server) == host.port)
        .ok_or_else(|| KError::Invalid(format!("{} is not a testenv server", host.label)))?;
    let expected_key = env
        .host_key_fingerprint(server)
        .map_err(|e| KError::Io(e.to_string()))?;
    let config = client::Config {
        preferred: Preferred {
            key: Cow::Borrowed(HOST_KEY_ALGORITHMS),
            ..Preferred::default()
        },
        nodelay: true,
        ..client::Config::default()
    };
    let handler = Client {
        expected_key,
        routes,
    };
    let address = (host.address.as_str(), host.port);
    let mut handle = client::connect(Arc::new(config), address, handler)
        .await
        .map_err(|e| KError::Connection(e.to_string()))?;
    let login = PrivateKeyWithHashAlg::new(Arc::clone(key), None);
    let auth = handle
        .authenticate_publickey(host.username.clone(), login)
        .await
        .map_err(|e| KError::AuthFailed(e.to_string()))?;
    if !auth.success() {
        return Err(KError::AuthFailed("the test key was refused".into()));
    }
    Ok(handle)
}
