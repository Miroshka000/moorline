//! Windows named pipe `\\.\pipe\moorline-agent-<SID>`: the first instance is created with
//! `FILE_FLAG_FIRST_PIPE_INSTANCE`, every instance with a DACL for the current user only and
//! `PIPE_REJECT_REMOTE_CLIENTS`. A client checks the server's user SID before it says anything.

use super::TransportError;
use crate::ipc::IpcEndpoint;
use crate::platform::{UserOnlyDescriptor, current_user_sid, process_user_sid};
use moorline_api::ipc::PIPE_NAME_PREFIX;
use moorline_api::{KError, KResult};
use std::ffi::{OsStr, OsString};
use std::io;
use std::os::windows::io::AsRawHandle;
use std::time::Duration;
use tokio::net::windows::named_pipe::{
    ClientOptions, NamedPipeClient, NamedPipeServer, ServerOptions,
};
use tokio::time::Instant;
use windows_sys::Win32::Foundation::ERROR_PIPE_BUSY;
use windows_sys::Win32::System::Pipes::GetNamedPipeServerProcessId;

pub(crate) type ServerStream = NamedPipeServer;
pub(crate) type ClientStream = NamedPipeClient;

/// SDDL rights on the pipe: generic all, for the current user only.
const PIPE_RIGHTS: &str = "GA";
/// How long a client waits for a free instance before reporting the pipe busy.
const BUSY_WAIT: Duration = Duration::from_secs(2);
const BUSY_RETRY: Duration = Duration::from_millis(50);

pub(crate) fn default_endpoint_name() -> KResult<OsString> {
    let sid = current_user_sid().map_err(|e| KError::Io(format!("current user SID: {e}")))?;
    Ok(format!("{PIPE_NAME_PREFIX}{sid}").into())
}

/// The pipe while this process serves it: one instance always waits for the next client.
pub(crate) struct Listener {
    name: OsString,
    security: UserOnlyDescriptor,
    waiting: NamedPipeServer,
}

impl Listener {
    /// Fails with `InUse` when any process already has an instance of this pipe.
    pub(crate) fn bind(endpoint: &IpcEndpoint) -> Result<Self, TransportError> {
        let security = UserOnlyDescriptor::for_current_user(PIPE_RIGHTS)?;
        let waiting = create_instance(endpoint.as_os_str(), &security, true).map_err(|e| {
            if e.kind() == io::ErrorKind::PermissionDenied {
                TransportError::InUse(endpoint.to_string())
            } else {
                e.into()
            }
        })?;
        Ok(Self {
            name: endpoint.as_os_str().to_owned(),
            security,
            waiting,
        })
    }

    /// The next client. The DACL already admits only this user.
    pub(crate) async fn accept(&mut self) -> Result<ServerStream, TransportError> {
        let connected = self.waiting.connect().await;
        let next = create_instance(&self.name, &self.security, false)?;
        let client = std::mem::replace(&mut self.waiting, next);
        connected?;
        Ok(client)
    }
}

fn create_instance(
    name: &OsStr,
    security: &UserOnlyDescriptor,
    first: bool,
) -> io::Result<NamedPipeServer> {
    let mut attributes = security.attributes();
    let mut options = ServerOptions::new();
    options
        .first_pipe_instance(first)
        .reject_remote_clients(true);
    // SAFETY: `attributes` is a valid SECURITY_ATTRIBUTES whose descriptor outlives this call.
    unsafe { options.create_with_security_attributes_raw(name, (&raw mut attributes).cast()) }
}

pub(crate) async fn connect(endpoint: &IpcEndpoint) -> Result<ClientStream, TransportError> {
    let deadline = Instant::now() + BUSY_WAIT;
    loop {
        match ClientOptions::new().open(endpoint.as_os_str()) {
            Ok(client) => {
                check_server_owner(&client, endpoint)?;
                return Ok(client);
            }
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) => {
                if Instant::now() >= deadline {
                    return Err(TransportError::Busy(endpoint.to_string()));
                }
                tokio::time::sleep(BUSY_RETRY).await;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(TransportError::NotListening(endpoint.to_string()));
            }
            Err(e) => return Err(e.into()),
        }
    }
}

/// The pipe server must run as this user; one we cannot even inspect counts as foreign.
fn check_server_owner(
    client: &NamedPipeClient,
    endpoint: &IpcEndpoint,
) -> Result<(), TransportError> {
    let mut pid = 0u32;
    // SAFETY: the handle belongs to a live pipe client for the duration of the call.
    if unsafe { GetNamedPipeServerProcessId(client.as_raw_handle(), &mut pid) } == 0 {
        return Err(io::Error::last_os_error().into());
    }
    let foreign = || TransportError::ForeignOwner(endpoint.to_string());
    let server = process_user_sid(pid).map_err(|_| foreign())?;
    if server != current_user_sid()? {
        return Err(foreign());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::wide_to_string;
    use std::ptr;
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Authorization::{
        ConvertSecurityDescriptorToStringSecurityDescriptorW, GetSecurityInfo, SDDL_REVISION_1,
        SE_KERNEL_OBJECT,
    };
    use windows_sys::Win32::Security::{DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR};

    /// The DACL of the pipe `client` is connected to, as SDDL.
    fn pipe_dacl(client: &NamedPipeClient) -> String {
        let mut descriptor = ptr::null_mut();
        // SAFETY: a live pipe handle opened with read access (READ_CONTROL included).
        let status = unsafe {
            GetSecurityInfo(
                client.as_raw_handle(),
                SE_KERNEL_OBJECT,
                DACL_SECURITY_INFORMATION,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                &mut descriptor,
            )
        };
        assert_eq!(status, 0, "GetSecurityInfo");
        let sddl = dacl_text(descriptor);
        // SAFETY: allocated by GetSecurityInfo and freed once.
        unsafe { LocalFree(descriptor) };
        sddl
    }

    /// The DACL of `descriptor` as Windows writes it: well-known accounts come out as aliases
    /// (`LA` is the built-in administrator, the account of hosted CI runners).
    fn dacl_text(descriptor: PSECURITY_DESCRIPTOR) -> String {
        let mut text = ptr::null_mut();
        // SAFETY: callers pass a valid descriptor; `text` is LocalAlloc'd on success.
        let ok = unsafe {
            ConvertSecurityDescriptorToStringSecurityDescriptorW(
                descriptor,
                SDDL_REVISION_1,
                DACL_SECURITY_INFORMATION,
                &mut text,
                ptr::null_mut(),
            )
        };
        assert_ne!(
            ok, 0,
            "ConvertSecurityDescriptorToStringSecurityDescriptorW"
        );
        // SAFETY: a NUL-terminated string from the call above.
        let sddl = unsafe { wide_to_string(text) };
        // SAFETY: allocated by the call above and freed once.
        unsafe { LocalFree(text.cast()) };
        sddl
    }

    #[tokio::test]
    async fn the_pipe_admits_the_current_user_only_and_only_once() {
        let endpoint = IpcEndpoint::at(format!(
            r"\\.\pipe\moorline-dacl-{:016x}",
            rand::random::<u64>()
        ));
        let _listener = Listener::bind(&endpoint).unwrap();
        let client = ClientOptions::new().open(endpoint.as_os_str()).unwrap();
        let dacl = pipe_dacl(&client);
        assert!(dacl.starts_with("D:P"), "inheritance is off: {dacl}");
        assert_eq!(dacl.matches("(A;").count(), 1, "one allow entry: {dacl}");
        // `GA` on a pipe is stored as `FA`.
        let this_user = UserOnlyDescriptor::for_current_user("FA").unwrap();
        assert_eq!(dacl, dacl_text(this_user.attributes().lpSecurityDescriptor));
        assert!(matches!(
            Listener::bind(&endpoint),
            Err(TransportError::InUse(_))
        ));
    }
}
