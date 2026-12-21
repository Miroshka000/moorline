//! The user SID of this process or of another one: the pipe name carries the current user's SID,
//! and the bridge checks that the pipe server runs as the same user before sending its token.

use super::local_buffer::{LocalBuffer, wide_to_string};
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr;
use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows_sys::Win32::Security::{GetTokenInformation, PSID, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::core::PWSTR;

/// SID (`S-1-5-21-…`) of the user this process runs as.
pub(crate) fn current_user_sid() -> io::Result<String> {
    // SAFETY: returns a pseudo-handle for this process; it needs no closing.
    let process = unsafe { GetCurrentProcess() };
    token_user_sid(process)
}

/// SID of the user process `pid` runs as. A process we may not query is an error, so an owner
/// check built on this fails closed.
pub(crate) fn process_user_sid(pid: u32) -> io::Result<String> {
    // SAFETY: plain FFI call; a null result is handled below.
    let raw = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if raw.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `raw` is a valid process handle that nothing else owns.
    let process = unsafe { OwnedHandle::from_raw_handle(raw) };
    token_user_sid(process.as_raw_handle())
}

fn token_user_sid(process: HANDLE) -> io::Result<String> {
    let mut raw_token: HANDLE = ptr::null_mut();
    // SAFETY: `process` is a live process handle or the current-process pseudo-handle.
    if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut raw_token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the call succeeded, so `raw_token` is a token handle that nothing else owns.
    let token = unsafe { OwnedHandle::from_raw_handle(raw_token) };
    let buffer = token_user(&token)?;
    // SAFETY: GetTokenInformation wrote a TOKEN_USER at the start of `buffer`, which is
    // 8-byte aligned; the SID it points to lives inside the same buffer.
    let user = unsafe { &*buffer.as_ptr().cast::<TOKEN_USER>() };
    sid_string(user.User.Sid)
}

/// The `TokenUser` information of `token`, in a buffer aligned for `TOKEN_USER`.
fn token_user(token: &OwnedHandle) -> io::Result<Vec<u64>> {
    let mut needed = 0u32;
    // SAFETY: a size query without a buffer; it reports the size it needs in `needed`.
    unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            ptr::null_mut(),
            0,
            &mut needed,
        )
    };
    if needed == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut buffer = vec![0u64; (needed as usize).div_ceil(size_of::<u64>())];
    // SAFETY: `buffer` is writable for at least `needed` bytes.
    let ok = unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            buffer.as_mut_ptr().cast(),
            needed,
            &mut needed,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(buffer)
}

fn sid_string(sid: PSID) -> io::Result<String> {
    let mut raw: PWSTR = ptr::null_mut();
    // SAFETY: `sid` points at a valid SID; on success `raw` is a LocalAlloc'd string.
    if unsafe { ConvertSidToStringSidW(sid, &mut raw) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let _owned = LocalBuffer(raw.cast());
    // SAFETY: ConvertSidToStringSidW returns a NUL-terminated UTF-16 string.
    Ok(unsafe { wide_to_string(raw) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_process_runs_as_the_current_user() {
        let sid = current_user_sid().unwrap();
        assert!(sid.starts_with("S-1-"), "{sid}");
        assert_eq!(process_user_sid(std::process::id()).unwrap(), sid);
    }

    #[test]
    fn a_missing_process_fails_closed() {
        // Process ids are multiples of 4, so this one never exists.
        assert!(process_user_sid(3).is_err());
    }
}
