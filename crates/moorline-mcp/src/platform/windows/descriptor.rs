//! A security descriptor whose DACL admits only the current user: the agent pipe and the token
//! file get it, so no other account (an administrator aside) can open them.

use super::current_user_sid;
use super::local_buffer::{LocalBuffer, to_wide};
use std::ffi::OsStr;
use std::io;
use std::path::Path;
use std::ptr;
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{
    DACL_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR,
    SECURITY_ATTRIBUTES, SetFileSecurityW,
};

/// Protected DACL (no inherited entries) with one allow entry for the current user.
pub(crate) struct UserOnlyDescriptor {
    descriptor: LocalBuffer,
}

// SAFETY: the descriptor is heap memory owned by this value and never written after creation;
// Windows APIs only read it, from any thread.
unsafe impl Send for UserOnlyDescriptor {}
// SAFETY: as above, shared references only ever read it.
unsafe impl Sync for UserOnlyDescriptor {}

impl UserOnlyDescriptor {
    /// `rights` are SDDL rights: `GA` (generic all) for the pipe, `FA` for files.
    pub(crate) fn for_current_user(rights: &str) -> io::Result<Self> {
        let sddl = format!("D:P(A;;{rights};;;{})", current_user_sid()?);
        let sddl = to_wide(OsStr::new(&sddl));
        let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();
        // SAFETY: `sddl` is NUL-terminated; on success `descriptor` is LocalAlloc'd.
        let ok = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self {
            descriptor: LocalBuffer(descriptor),
        })
    }

    /// Attributes pointing at this descriptor; valid while `self` lives.
    pub(crate) fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.descriptor.0,
            bInheritHandle: 0,
        }
    }

    /// Replaces the DACL of the file at `path` with this one and turns inheritance off.
    pub(crate) fn apply_to_file(&self, path: &Path) -> io::Result<()> {
        let path = to_wide(path.as_os_str());
        // SAFETY: `path` is NUL-terminated and the descriptor is valid while `self` lives.
        let ok = unsafe {
            SetFileSecurityW(
                path.as_ptr(),
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                self.descriptor.0,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_gets_a_dacl_for_the_current_user_only() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("token");
        std::fs::write(&path, "x").unwrap();
        UserOnlyDescriptor::for_current_user("FA")
            .unwrap()
            .apply_to_file(&path)
            .unwrap();
        let output = std::process::Command::new("icacls")
            .arg(&path)
            .output()
            .unwrap();
        let listing = String::from_utf8_lossy(&output.stdout);
        let user = std::env::var("USERNAME").unwrap();
        let entries: Vec<_> = listing.lines().filter(|line| line.contains(":(")).collect();
        assert_eq!(entries.len(), 1, "{listing}");
        assert!(entries[0].contains(&user), "{listing}");
        assert!(
            !entries[0].contains("(I)"),
            "inherited entries stay off: {listing}"
        );
    }
}
