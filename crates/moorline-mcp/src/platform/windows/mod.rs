//! Windows: user SIDs, a DACL that admits only the current user, owner-only files.

mod descriptor;
mod local_buffer;
mod sid;

pub(crate) use descriptor::*;
#[cfg(test)]
pub(crate) use local_buffer::wide_to_string;
pub(crate) use sid::*;

use std::fs::{self, OpenOptions};
use std::io;
use std::path::Path;

/// SDDL rights for files: full file access.
const FILE_ALL_ACCESS: &str = "FA";

/// Creates `path` for writing with a protected DACL that admits only the current user, before
/// anything is written to it. Fails if it exists.
pub(crate) fn create_owner_only_file(path: &Path) -> io::Result<fs::File> {
    let file = OpenOptions::new().write(true).create_new(true).open(path)?;
    if let Err(error) = restrict_to_owner(path) {
        drop(file);
        // The file is still empty: removing it loses nothing, keeping it would leave a
        // half-made file behind; a failed removal changes nothing about the error reported.
        let _ = fs::remove_file(path);
        return Err(error);
    }
    Ok(file)
}

/// Replaces the DACL of an existing file with one that admits only the current user.
pub(crate) fn restrict_to_owner(path: &Path) -> io::Result<()> {
    UserOnlyDescriptor::for_current_user(FILE_ALL_ACCESS)?.apply_to_file(path)
}
