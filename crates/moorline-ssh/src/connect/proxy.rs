//! The transport of a chain's first hop: straight TCP, SOCKS5, HTTP CONNECT or a ProxyCommand.

use super::{http_connect, proxy_command, proxy_line, socks5, tcp};
use moorline_api::KResult;
use moorline_api::model::{Host, ProxyServer, ProxySpec};
use moorline_api::secret::Secret;
use moorline_api::store::SecretSource;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};

/// Anything an SSH connection can run over.
pub(crate) trait Transport: AsyncRead + AsyncWrite + Send + Unpin + 'static {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin + 'static> Transport for T {}

pub(crate) type BoxedTransport = Box<dyn Transport>;

/// Login of a SOCKS5 or HTTP proxy; the password is the proxy's `Password` identity.
pub(crate) struct ProxyLogin {
    pub user: String,
    pub password: Secret,
}

/// Opens the connection to `hop` the way its `proxy` says.
pub(crate) async fn open(
    hop: &Host,
    secrets: &dyn SecretSource,
    keepalive: Duration,
) -> KResult<BoxedTransport> {
    match &hop.proxy {
        None => Ok(Box::new(
            tcp::connect(&hop.address, hop.port, keepalive).await?,
        )),
        Some(ProxySpec::Socks5(server)) => {
            let login = login(server, secrets).await?;
            let mut stream = tcp::connect(&server.address, server.port, keepalive).await?;
            socks5::connect(&mut stream, &hop.address, hop.port, login.as_ref()).await?;
            Ok(Box::new(stream))
        }
        Some(ProxySpec::Http(server)) => {
            let login = login(server, secrets).await?;
            let mut stream = tcp::connect(&server.address, server.port, keepalive).await?;
            http_connect::connect(&mut stream, &hop.address, hop.port, login.as_ref()).await?;
            Ok(Box::new(stream))
        }
        Some(ProxySpec::Command { command }) => Ok(Box::new(proxy_command::spawn(
            &proxy_line::expand(command, hop)?,
        )?)),
    }
}

async fn login(server: &ProxyServer, secrets: &dyn SecretSource) -> KResult<Option<ProxyLogin>> {
    let Some(user) = &server.username else {
        return Ok(None);
    };
    let password = match server.identity {
        Some(identity) => secrets.secret(identity).await?,
        None => None,
    };
    Ok(Some(ProxyLogin {
        user: user.clone(),
        password: password.unwrap_or_else(|| Secret::new(String::new())),
    }))
}
