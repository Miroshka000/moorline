//! Unix socket in a private directory (0700), the socket itself 0600; both ends check that the
//! peer runs as the same uid.

use super::TransportError;
use crate::ipc::IpcEndpoint;
use crate::platform::{OWNER_ONLY_FILE_MODE, current_uid, ensure_private_dir};
use moorline_api::ipc::SOCKET_FILE_NAME;
use moorline_api::paths::APP_DIR_NAME;
use moorline_api::{KError, KResult};
use std::ffi::OsString;
use std::fs::{self, Permissions};
use std::io;
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use tokio::net::{UnixListener, UnixStream};

pub(crate) type ServerStream = UnixStream;
pub(crate) type ClientStream = UnixStream;

pub(crate) fn default_endpoint_name() -> KResult<OsString> {
    let dir = if cfg!(target_os = "macos") {
        dirs::data_dir()
            .ok_or_else(|| KError::Internal("no data directory".to_owned()))?
            .join(APP_DIR_NAME)
    } else {
        dirs::runtime_dir().map_or_else(
            || std::env::temp_dir().join(format!("{APP_DIR_NAME}-{}", current_uid())),
            |runtime| runtime.join(APP_DIR_NAME),
        )
    };
    Ok(dir.join(SOCKET_FILE_NAME).into_os_string())
}

/// A bound socket; dropping it removes the socket file if that file is still this one.
pub(crate) struct Listener {
    listener: UnixListener,
    path: PathBuf,
    inode: u64,
}

impl Listener {
    pub(crate) fn bind(endpoint: &IpcEndpoint) -> Result<Self, TransportError> {
        let path = PathBuf::from(endpoint.as_os_str());
        if let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
            ensure_private_dir(dir)?;
        }
        let listener = match UnixListener::bind(&path) {
            Err(e) if e.kind() == io::ErrorKind::AddrInUse => {
                remove_stale_socket(&path, endpoint)?;
                UnixListener::bind(&path)?
            }
            bound => bound?,
        };
        fs::set_permissions(&path, Permissions::from_mode(OWNER_ONLY_FILE_MODE))?;
        let inode = fs::metadata(&path)?.ino();
        Ok(Self {
            listener,
            path,
            inode,
        })
    }

    /// The next client; one running as another user is refused with `ForeignOwner`.
    pub(crate) async fn accept(&mut self) -> Result<ServerStream, TransportError> {
        let (stream, _) = self.listener.accept().await?;
        check_peer(&stream, &self.path.display().to_string())?;
        Ok(stream)
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let still_ours = fs::metadata(&self.path).is_ok_and(|meta| meta.ino() == self.inode);
        if still_ours && let Err(e) = fs::remove_file(&self.path) {
            tracing::warn!(path = %self.path.display(), error = %e, "could not remove the agent socket");
        }
    }
}

/// The path is taken: a socket something answers on is in use; a socket nobody answers on was
/// left by a crashed app and is removed. Anything that is not a socket is left alone.
fn remove_stale_socket(path: &Path, endpoint: &IpcEndpoint) -> Result<(), TransportError> {
    if !fs::symlink_metadata(path)?.file_type().is_socket() {
        let taken = format!("{} exists and is not a socket", path.display());
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, taken).into());
    }
    match std::os::unix::net::UnixStream::connect(path) {
        Ok(_) => Err(TransportError::InUse(endpoint.to_string())),
        Err(e) if e.kind() == io::ErrorKind::ConnectionRefused => Ok(fs::remove_file(path)?),
        Err(e) => Err(e.into()),
    }
}

pub(crate) async fn connect(endpoint: &IpcEndpoint) -> Result<ClientStream, TransportError> {
    let stream = match UnixStream::connect(Path::new(endpoint.as_os_str())).await {
        Ok(stream) => stream,
        Err(e) => return Err(connect_error(e, endpoint)),
    };
    check_peer(&stream, &endpoint.to_string())?;
    Ok(stream)
}

fn connect_error(error: io::Error, endpoint: &IpcEndpoint) -> TransportError {
    match error.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused => {
            TransportError::NotListening(endpoint.to_string())
        }
        // The listener's backlog is full.
        io::ErrorKind::WouldBlock => TransportError::Busy(endpoint.to_string()),
        _ => error.into(),
    }
}

fn check_peer(stream: &UnixStream, what: &str) -> Result<(), TransportError> {
    if stream.peer_cred()?.uid() != current_uid() {
        return Err(TransportError::ForeignOwner(what.to_owned()));
    }
    Ok(())
}
