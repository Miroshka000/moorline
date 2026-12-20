//! Files only the current user may read or change: the bridge token and the app path.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Writes `contents` to `path`, readable and writable by the current user only (0600 on Unix,
/// a protected DACL with one entry on Windows). The file is replaced atomically: a reader sees
/// the old contents or the new ones, never a part.
pub fn write_private(path: &Path, contents: &[u8]) -> io::Result<()> {
    let temp = temp_path(path)?;
    let written = write_new_private(&temp, contents).and_then(|()| fs::rename(&temp, path));
    if written.is_err() {
        // Best effort: a stale temp file holds nothing the target does not.
        let _cleanup = fs::remove_file(&temp);
    }
    written
}

/// Narrows an existing file to the current user, e.g. one copied over from another machine.
pub fn restrict_to_owner(path: &Path) -> io::Result<()> {
    platform::restrict(path)
}

fn write_new_private(path: &Path, contents: &[u8]) -> io::Result<()> {
    let mut file = platform::create_private(path)?;
    file.write_all(contents)?;
    file.sync_all()
}

fn temp_path(path: &Path) -> io::Result<PathBuf> {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a private file needs a folder and a name",
        ));
    };
    let suffix: u64 = rand::random();
    let mut temp = name.to_os_string();
    temp.push(format!(".{suffix:016x}.tmp"));
    Ok(dir.join(temp))
}

#[cfg(unix)]
mod platform {
    use std::fs::{self, File, OpenOptions, Permissions};
    use std::io;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    use std::path::Path;

    const OWNER_ONLY: u32 = 0o600;

    pub(super) fn create_private(path: &Path) -> io::Result<File> {
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(OWNER_ONLY)
            .open(path)
    }

    pub(super) fn restrict(path: &Path) -> io::Result<()> {
        fs::set_permissions(path, Permissions::from_mode(OWNER_ONLY))
    }
}

#[cfg(windows)]
mod platform {
    use std::fs::{File, OpenOptions};
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, HANDLE};
    use windows_sys::Win32::Security::Authorization::{SE_FILE_OBJECT, SetNamedSecurityInfoW};
    use windows_sys::Win32::Security::{
        ACCESS_ALLOWED_ACE, ACL, ACL_REVISION, AddAccessAllowedAce, DACL_SECURITY_INFORMATION,
        GetLengthSid, GetTokenInformation, InitializeAcl, PROTECTED_DACL_SECURITY_INFORMATION,
        PSID, TOKEN_QUERY, TOKEN_USER, TokenUser,
    };
    use windows_sys::Win32::Storage::FileSystem::FILE_ALL_ACCESS;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    pub(super) fn create_private(path: &Path) -> io::Result<File> {
        // Created empty, narrowed, and only then written: the secret never sits in a file
        // with the folder's inherited permissions.
        let file = OpenOptions::new().write(true).create_new(true).open(path)?;
        restrict(path)?;
        Ok(file)
    }

    /// Replaces the DACL with one entry, full access for the current user, and stops
    /// inheritance from the folder.
    pub(super) fn restrict(path: &Path) -> io::Result<()> {
        let user = TokenUserBuffer::current()?;
        let sid = user.sid();
        // SAFETY: `sid` points into `user`, a TOKEN_USER filled by GetTokenInformation.
        let sid_len = unsafe { GetLengthSid(sid) } as usize;
        let acl_len =
            size_of::<ACL>() + size_of::<ACCESS_ALLOWED_ACE>() - size_of::<u32>() + sid_len;
        // u64 storage keeps the ACL aligned as Windows expects.
        let mut acl_storage = vec![0u64; acl_len.div_ceil(size_of::<u64>())];
        let acl = acl_storage.as_mut_ptr().cast::<ACL>();
        let acl_len = u32::try_from(acl_len).map_err(io::Error::other)?;
        // SAFETY: `acl` points to `acl_len` writable, aligned bytes; `sid` is a valid SID.
        unsafe {
            if InitializeAcl(acl, acl_len, ACL_REVISION) == 0 {
                return Err(io::Error::last_os_error());
            }
            if AddAccessAllowedAce(acl, ACL_REVISION, FILE_ALL_ACCESS, sid) == 0 {
                return Err(io::Error::last_os_error());
            }
        }
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        // SAFETY: `wide` is NUL-terminated; `acl` was initialized above and outlives the call.
        let status = unsafe {
            SetNamedSecurityInfoW(
                wide.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                null_mut(),
                null_mut(),
                acl,
                null(),
            )
        };
        if status != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(status as i32));
        }
        Ok(())
    }

    /// The TOKEN_USER of this process, in storage aligned for it.
    pub(super) struct TokenUserBuffer(Vec<u64>);

    impl TokenUserBuffer {
        pub(super) fn current() -> io::Result<Self> {
            let token = ProcessToken::open()?;
            let mut needed = 0u32;
            // SAFETY: a size query: no buffer, `needed` receives the size.
            unsafe { GetTokenInformation(token.0, TokenUser, null_mut(), 0, &mut needed) };
            if needed == 0 {
                return Err(io::Error::last_os_error());
            }
            let mut storage = vec![0u64; (needed as usize).div_ceil(size_of::<u64>())];
            // SAFETY: `storage` holds at least `needed` writable, aligned bytes.
            let filled = unsafe {
                GetTokenInformation(
                    token.0,
                    TokenUser,
                    storage.as_mut_ptr().cast(),
                    needed,
                    &mut needed,
                )
            };
            if filled == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(Self(storage))
        }

        pub(super) fn sid(&self) -> PSID {
            // SAFETY: the buffer was filled with a TOKEN_USER by GetTokenInformation.
            unsafe { (*self.0.as_ptr().cast::<TOKEN_USER>()).User.Sid }
        }
    }

    struct ProcessToken(HANDLE);

    impl ProcessToken {
        fn open() -> io::Result<Self> {
            let mut token: HANDLE = null_mut();
            // SAFETY: the pseudo handle of the current process needs no closing.
            if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(Self(token))
        }
    }

    impl Drop for ProcessToken {
        fn drop(&mut self) {
            // SAFETY: the handle came from OpenProcessToken and is closed once.
            unsafe { CloseHandle(self.0) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contents_are_replaced_atomically() {
        let dir = tempfile::tempdir().ok();
        let Some(dir) = dir else { return };
        let path = dir.path().join("agent.token");
        write_private(&path, b"first").ok();
        write_private(&path, b"second").ok();
        assert_eq!(fs::read(&path).ok(), Some(b"second".to_vec()));
        let leftovers = fs::read_dir(dir.path()).map(|d| d.count()).ok();
        assert_eq!(leftovers, Some(1), "no temp files stay behind");
    }

    #[cfg(unix)]
    #[test]
    fn only_the_owner_may_read_it() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().ok();
        let Some(dir) = dir else { return };
        let path = dir.path().join("app_path");
        write_private(&path, b"/usr/bin/moorline").ok();
        let mode = fs::metadata(&path)
            .map(|m| m.permissions().mode() & 0o777)
            .ok();
        assert_eq!(mode, Some(0o600));
    }

    #[cfg(windows)]
    #[test]
    fn only_the_owner_may_read_it() {
        let dir = tempfile::tempdir().ok();
        let Some(dir) = dir else { return };
        let path = dir.path().join("agent.token");
        assert!(write_private(&path, b"secret").is_ok());
        assert_eq!(windows_dacl::single_owner_entry(&path).ok(), Some(true));
    }

    #[cfg(windows)]
    mod windows_dacl {
        use super::super::platform::TokenUserBuffer;
        use std::io;
        use std::os::windows::ffi::OsStrExt;
        use std::path::Path;
        use std::ptr::null_mut;
        use windows_sys::Win32::Foundation::{ERROR_SUCCESS, LocalFree};
        use windows_sys::Win32::Security::Authorization::{GetNamedSecurityInfoW, SE_FILE_OBJECT};
        use windows_sys::Win32::Security::{
            ACCESS_ALLOWED_ACE, ACL, DACL_SECURITY_INFORMATION, EqualSid, GetAce,
            PSECURITY_DESCRIPTOR,
        };

        /// The file's DACL has exactly one entry, for the current user.
        pub(super) fn single_owner_entry(path: &Path) -> io::Result<bool> {
            let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
            let mut dacl: *mut ACL = null_mut();
            let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();
            // SAFETY: out-pointers are valid; the descriptor is freed below.
            let status = unsafe {
                GetNamedSecurityInfoW(
                    wide.as_ptr(),
                    SE_FILE_OBJECT,
                    DACL_SECURITY_INFORMATION,
                    null_mut(),
                    null_mut(),
                    &mut dacl,
                    null_mut(),
                    &mut descriptor,
                )
            };
            if status != ERROR_SUCCESS {
                return Err(io::Error::from_raw_os_error(status as i32));
            }
            let user = TokenUserBuffer::current()?;
            // SAFETY: `dacl` points into `descriptor`, alive until LocalFree.
            let single = unsafe {
                let mut ace: *mut core::ffi::c_void = null_mut();
                (*dacl).AceCount == 1
                    && GetAce(dacl, 0, &mut ace) != 0
                    && EqualSid(
                        (&raw mut (*ace.cast::<ACCESS_ALLOWED_ACE>()).SidStart).cast(),
                        user.sid(),
                    ) != 0
            };
            // SAFETY: allocated by GetNamedSecurityInfoW.
            unsafe { LocalFree(descriptor) };
            Ok(single)
        }
    }
}
