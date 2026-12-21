//! The first frame of a connection: `Hello` with the right protocol and token, or nothing.

use super::client_name::sanitize;
use super::outbox::Outbox;
use super::shared::{Phase, Shared};
use crate::ipc::frames::FrameReader;
use crate::ipc::refusals::{BAD_TOKEN, HANDING_OVER};
use moorline_api::agent::CallContext;
use moorline_api::ipc::{ClientFrame, Hello, IPC_PROTOCOL_VERSION, ServerFrame};
use tokio::io::AsyncRead;
use zeroize::Zeroize;

/// An authenticated connection: who calls, and which token generation let it in.
pub(super) struct Session {
    pub(super) cx: CallContext,
    pub(super) token_generation: u64,
}

/// Reads `Hello` and answers `HelloOk` or `HelloErr`; `None` means: close the connection.
pub(super) async fn handshake<R: AsyncRead + Unpin>(
    reader: &mut FrameReader<R>,
    outbox: &Outbox,
    shared: &Shared,
) -> Option<Session> {
    let mut hello = read_hello(reader, shared).await?;
    let token = shared.token.borrow().clone();
    let token_matches = token.token.matches(&hello.token);
    hello.token.zeroize();
    if let Err(message) = admit(&hello, token_matches, shared) {
        outbox.send(ServerFrame::HelloErr { message });
        return None;
    }
    outbox.send(ServerFrame::HelloOk {
        app_version: shared.app_version.clone(),
        headless: shared.headless,
    });
    let client = sanitize(&hello.client);
    tracing::info!(%client, bridge = %sanitize(&hello.bridge_version), "a bridge connected");
    Some(Session {
        cx: CallContext { client },
        token_generation: token.generation,
    })
}

async fn read_hello<R: AsyncRead + Unpin>(
    reader: &mut FrameReader<R>,
    shared: &Shared,
) -> Option<Hello> {
    let first =
        tokio::time::timeout(shared.limits.hello_timeout, reader.next::<ClientFrame>()).await;
    match first {
        Ok(Ok(Some(ClientFrame::Hello(hello)))) => Some(hello),
        Ok(Ok(None)) => {
            tracing::debug!("a connection closed before Hello");
            None
        }
        Ok(Ok(Some(_))) => {
            tracing::warn!("closing a connection that did not start with Hello");
            None
        }
        Ok(Err(e)) => {
            tracing::warn!(error = %e, "closing a connection with an unreadable Hello");
            None
        }
        Err(_) => {
            tracing::warn!("closing a connection that sent no Hello in time");
            None
        }
    }
}

fn admit(hello: &Hello, token_matches: bool, shared: &Shared) -> Result<(), String> {
    if hello.protocol != IPC_PROTOCOL_VERSION {
        return Err(format!(
            "IPC protocol {} is not supported: this app speaks {IPC_PROTOCOL_VERSION}",
            hello.protocol
        ));
    }
    if !token_matches {
        tracing::warn!("refusing a bridge with a wrong agent token");
        return Err(BAD_TOKEN.to_owned());
    }
    if shared.phase() != Phase::Serving {
        return Err(HANDING_OVER.to_owned());
    }
    Ok(())
}
