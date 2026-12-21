//! [`IpcClient`]: one authenticated connection to the app. Calls run concurrently; dropping a
//! call before its answer sends `Cancel`, so the app withdraws its pending approval.

use super::incoming::{CatalogEntry, Incoming};
use super::routes::{Reply, Routes};
use crate::AgentToken;
use crate::ipc::IpcEndpoint;
use crate::ipc::frames::{FrameError, FrameReader, FrameWriter};
use crate::ipc::refusals::{BAD_TOKEN, HANDING_OVER};
use crate::ipc::transport;
use moorline_api::ipc::{ClientFrame, Hello, IPC_PROTOCOL_VERSION, Request};
use moorline_api::{KError, KResult};
use serde_json::Value;
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc;
use tokio::task::AbortHandle;
use zeroize::Zeroize;

/// How long the app may take to answer `Hello` and `Handover`.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(10);

/// Who connects: the MCP client's name (or `moorline-app` for a GUI taking over) and the
/// version of the program connecting.
#[derive(Debug, Clone)]
pub struct ClientIdentity {
    pub name: String,
    pub version: String,
}

/// What the app said in `HelloOk`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppInfo {
    pub app_version: String,
    pub headless: bool,
}

/// A connection to the app. Cheap to clone; closed when the last clone is dropped.
#[derive(Clone)]
pub struct IpcClient {
    link: Arc<Link>,
}

struct Link {
    routes: Arc<Routes>,
    outbox: mpsc::UnboundedSender<ClientFrame>,
    next_id: AtomicU64,
    app: AppInfo,
    reader: AbortHandle,
}

impl Drop for Link {
    fn drop(&mut self) {
        // The writer ends with the outbox; the reader would otherwise wait for the app forever.
        self.reader.abort();
    }
}

impl fmt::Debug for IpcClient {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IpcClient")
            .field("app", &self.link.app)
            .field("closed", &self.is_closed())
            .finish()
    }
}

impl IpcClient {
    /// Connects to the app at `endpoint` and introduces itself with `token`.
    pub async fn connect(
        endpoint: &IpcEndpoint,
        token: &AgentToken,
        identity: &ClientIdentity,
    ) -> KResult<Self> {
        let stream = transport::connect(endpoint).await?;
        Self::handshake(stream, token, identity).await
    }

    /// Says `Hello` on a connected stream. A refusal while the app hands over is `Disconnected`
    /// (try again shortly), a wrong token `AuthFailed`.
    pub(crate) async fn handshake<S>(
        stream: S,
        token: &AgentToken,
        identity: &ClientIdentity,
    ) -> KResult<Self>
    where
        S: AsyncRead + AsyncWrite + Send + Unpin + 'static,
    {
        let (read, write) = tokio::io::split(stream);
        let mut reader = FrameReader::new(read);
        let mut writer = FrameWriter::new(write);
        send_hello(&mut writer, token, identity).await?;
        let answer = tokio::time::timeout(ANSWER_TIMEOUT, reader.next::<Incoming>()).await;
        let app = match answer {
            Ok(Ok(Some(Incoming::HelloOk {
                app_version,
                headless,
            }))) => AppInfo {
                app_version,
                headless,
            },
            Ok(Ok(Some(Incoming::HelloErr { message }))) => return Err(refused(message)),
            Ok(Ok(Some(_))) => {
                return Err(KError::Internal(
                    "the app skipped its Hello answer".to_owned(),
                ));
            }
            Ok(Ok(None)) => return Err(KError::Disconnected),
            Ok(Err(e)) => return Err(frame_error(e)),
            Err(_) => {
                return Err(KError::Timeout {
                    secs: ANSWER_TIMEOUT.as_secs(),
                });
            }
        };
        Ok(Self::start(reader, writer, app))
    }

    fn start<R, W>(reader: FrameReader<R>, writer: FrameWriter<W>, app: AppInfo) -> Self
    where
        R: AsyncRead + Send + Unpin + 'static,
        W: AsyncWrite + Send + Unpin + 'static,
    {
        let routes = Arc::new(Routes::default());
        let (outbox, frames) = mpsc::unbounded_channel();
        let reader = tokio::spawn(read_replies(reader, Arc::clone(&routes))).abort_handle();
        tokio::spawn(write_frames(writer, frames, Arc::clone(&routes)));
        Self {
            link: Arc::new(Link {
                routes,
                outbox,
                next_id: AtomicU64::new(1),
                app,
                reader,
            }),
        }
    }

    /// What the app said about itself in `HelloOk`.
    pub fn app(&self) -> &AppInfo {
        &self.link.app
    }

    /// Whether the connection has ended (the app left, or a frame could not be read).
    pub fn is_closed(&self) -> bool {
        self.link.routes.is_closed()
    }

    /// Resolves when the connection ends.
    pub async fn closed(&self) {
        self.link.routes.closed().await;
    }

    /// Whether both handles use the same connection.
    pub(crate) fn same_connection(&self, other: &IpcClient) -> bool {
        Arc::ptr_eq(&self.link, &other.link)
    }

    /// Calls tool `method` with `params` and waits for its result.
    pub async fn call(&self, method: &str, params: Value) -> KResult<Value> {
        let id = self.next_id();
        let request = ClientFrame::Request(Request {
            id,
            method: method.to_owned(),
            params,
        });
        match self.request(id, request).await? {
            Reply::Outcome(outcome) => outcome,
            Reply::Tools(_) => Err(KError::Internal(
                "the app answered a call with tools".to_owned(),
            )),
        }
    }

    /// The app's tool catalog, in MCP order.
    pub async fn list_tools(&self) -> KResult<Vec<CatalogEntry>> {
        let id = self.next_id();
        match self.request(id, ClientFrame::ListTools { id }).await? {
            Reply::Tools(tools) => Ok(tools),
            Reply::Outcome(outcome) => {
                outcome?;
                Err(KError::Internal(
                    "the app answered ListTools with a result".to_owned(),
                ))
            }
        }
    }

    /// Asks a headless app to hand the endpoint over; returns how many calls it still finishes.
    /// The app then closes this connection once it has released the endpoint.
    pub async fn handover(&self) -> KResult<u32> {
        let accepted = self.link.routes.expect_handover()?;
        self.link.send(ClientFrame::Handover)?;
        match tokio::time::timeout(ANSWER_TIMEOUT, accepted).await {
            Ok(Ok(in_flight)) => Ok(in_flight),
            Ok(Err(_)) => Err(KError::Disconnected),
            Err(_) => Err(KError::Timeout {
                secs: ANSWER_TIMEOUT.as_secs(),
            }),
        }
    }

    fn next_id(&self) -> u64 {
        self.link.next_id.fetch_add(1, Ordering::Relaxed)
    }

    async fn request(&self, id: u64, frame: ClientFrame) -> KResult<Reply> {
        let answer = self.link.routes.expect(id)?;
        let mut pending = Pending {
            link: &self.link,
            id,
            answered: false,
        };
        self.link.send(frame)?;
        let reply = answer.await.map_err(|_| KError::Disconnected);
        pending.answered = true;
        reply
    }
}

impl Link {
    fn send(&self, frame: ClientFrame) -> KResult<()> {
        self.outbox.send(frame).map_err(|_| KError::Disconnected)
    }
}

/// A request waiting for its answer. Dropped before the answer (the caller gave up), it tells
/// the app to cancel the call.
struct Pending<'a> {
    link: &'a Link,
    id: u64,
    answered: bool,
}

impl Drop for Pending<'_> {
    fn drop(&mut self) {
        if self.answered {
            return;
        }
        self.link.routes.forget(self.id);
        if self.link.send(ClientFrame::Cancel { id: self.id }).is_err() {
            tracing::debug!(id = self.id, "the connection is gone; nothing to cancel");
        }
    }
}

async fn send_hello<W: AsyncWrite + Unpin>(
    writer: &mut FrameWriter<W>,
    token: &AgentToken,
    identity: &ClientIdentity,
) -> KResult<()> {
    let mut hello = ClientFrame::Hello(Hello {
        protocol: IPC_PROTOCOL_VERSION,
        token: token.expose().to_owned(),
        client: identity.name.clone(),
        bridge_version: identity.version.clone(),
    });
    let sent = writer.send_secret(&hello).await;
    if let ClientFrame::Hello(hello) = &mut hello {
        hello.token.zeroize();
    }
    sent.map_err(frame_error)
}

async fn read_replies<R: AsyncRead + Unpin>(mut reader: FrameReader<R>, routes: Arc<Routes>) {
    loop {
        match reader.next::<Incoming>().await {
            Ok(Some(incoming)) => {
                if routes.deliver(incoming).is_break() {
                    break;
                }
            }
            Ok(None) => break,
            Err(e) => {
                tracing::warn!(error = %e, "closing the connection to the app after a bad frame");
                break;
            }
        }
    }
    routes.close();
}

/// Writes queued frames until the client is dropped or the connection ends; either way the
/// stream is let go at once (on Windows an open client handle keeps the pipe name alive).
async fn write_frames<W: AsyncWrite + Unpin>(
    mut writer: FrameWriter<W>,
    mut frames: mpsc::UnboundedReceiver<ClientFrame>,
    routes: Arc<Routes>,
) {
    loop {
        let frame = tokio::select! {
            frame = frames.recv() => frame,
            () = routes.closed() => None,
        };
        let Some(frame) = frame else {
            return;
        };
        match writer.send(&frame).await {
            Ok(()) => {}
            Err(FrameError::TooLong) => {
                if let ClientFrame::Request(request) = frame {
                    routes.fail(
                        request.id,
                        KError::Invalid("the request is larger than 4 MiB".to_owned()),
                    );
                }
            }
            Err(e) => {
                tracing::debug!(error = %e, "the connection to the app stopped taking frames");
                routes.close();
                return;
            }
        }
    }
}

/// What a `HelloErr` means for the caller.
fn refused(message: String) -> KError {
    match message.as_str() {
        HANDING_OVER => KError::Disconnected,
        BAD_TOKEN => KError::AuthFailed(message),
        _ => KError::Connection(format!("the app refused the bridge: {message}")),
    }
}

fn frame_error(error: FrameError) -> KError {
    match error {
        FrameError::Io(e) => KError::Io(e.to_string()),
        other => KError::Internal(other.to_string()),
    }
}
