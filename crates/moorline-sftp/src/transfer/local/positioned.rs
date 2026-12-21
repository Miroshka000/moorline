//! Opening files on this machine and reading or writing them at an offset (blocking).

use super::io_error;
use moorline_api::KResult;
use std::fs::{File, OpenOptions};
use std::io;

pub(crate) fn open_read(path: &str) -> KResult<File> {
    File::open(path).map_err(|e| io_error(path, e))
}

/// Opens the part file `path` for positioned writes. `fresh` starts it anew: whatever is under
/// that name is removed and the file is created exclusively, so a symlink planted there (in a
/// shared folder) is never written through. Otherwise the existing part is opened.
pub(crate) fn open_write(path: &str, fresh: bool) -> KResult<File> {
    if !fresh {
        return OpenOptions::new()
            .write(true)
            .open(path)
            .map_err(|e| io_error(path, e));
    }
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(io_error(path, error)),
        Ok(()) | Err(_) => {}
    }
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| io_error(path, e))
}

#[cfg(unix)]
fn read_once(file: &File, buf: &mut [u8], offset: u64) -> io::Result<usize> {
    std::os::unix::fs::FileExt::read_at(file, buf, offset)
}

#[cfg(windows)]
fn read_once(file: &File, buf: &mut [u8], offset: u64) -> io::Result<usize> {
    std::os::windows::fs::FileExt::seek_read(file, buf, offset)
}

#[cfg(unix)]
fn write_once(file: &File, buf: &[u8], offset: u64) -> io::Result<usize> {
    std::os::unix::fs::FileExt::write_at(file, buf, offset)
}

#[cfg(windows)]
fn write_once(file: &File, buf: &[u8], offset: u64) -> io::Result<usize> {
    std::os::windows::fs::FileExt::seek_write(file, buf, offset)
}

/// `len` bytes at `offset`, fewer only at the end of the file.
pub(crate) fn read_at(file: &File, offset: u64, len: u32) -> io::Result<Vec<u8>> {
    let mut buf = vec![0u8; len as usize];
    let mut filled = 0;
    while filled < buf.len() {
        match read_once(file, &mut buf[filled..], offset + filled as u64) {
            Ok(0) => break,
            Ok(read) => filled += read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    buf.truncate(filled);
    Ok(buf)
}

pub(crate) fn write_at(file: &File, offset: u64, data: &[u8]) -> io::Result<()> {
    let mut written = 0;
    while written < data.len() {
        match write_once(file, &data[written..], offset + written as u64) {
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(count) => written += count,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn a_fresh_part_replaces_what_was_there() {
        let dir = tempfile::tempdir().unwrap();
        let part = dir.path().join("x.moorline-part");
        let path = part.to_string_lossy().into_owned();
        std::fs::write(&part, b"old content").unwrap();
        let kept = open_write(&path, false).unwrap();
        drop(kept);
        assert_eq!(std::fs::read(&part).unwrap(), b"old content");
        let fresh = open_write(&path, true).unwrap();
        write_at(&fresh, 0, b"new").unwrap();
        drop(fresh);
        assert_eq!(std::fs::read(&part).unwrap(), b"new");
    }

    /// Plants `part` as a link to `victim`, starts a fresh part there and writes through it.
    fn write_over_planted(plant: impl Fn(&Path, &Path) -> io::Result<()>) -> io::Result<()> {
        let dir = tempfile::tempdir().unwrap();
        let victim = dir.path().join("victim");
        std::fs::write(&victim, b"precious").unwrap();
        let part = dir.path().join("x.moorline-part");
        plant(&victim, &part)?;
        let file = open_write(&part.to_string_lossy(), true).unwrap();
        write_at(&file, 0, b"download").unwrap();
        drop(file);
        assert_eq!(std::fs::read(&victim).unwrap(), b"precious");
        assert_eq!(std::fs::read(&part).unwrap(), b"download");
        Ok(())
    }

    #[test]
    fn a_planted_hard_link_is_not_written_through() {
        write_over_planted(|victim, part| std::fs::hard_link(victim, part)).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_planted_symlink_is_not_written_through() {
        write_over_planted(|victim, part| std::os::unix::fs::symlink(victim, part)).unwrap();
    }

    /// Creating a symlink on Windows needs Developer Mode or an elevated process.
    #[cfg(windows)]
    #[test]
    fn a_planted_symlink_is_not_written_through() {
        const ERROR_PRIVILEGE_NOT_HELD: i32 = 1314;
        let planted =
            write_over_planted(|victim, part| std::os::windows::fs::symlink_file(victim, part));
        match planted {
            Ok(()) => {}
            Err(error) if error.raw_os_error() == Some(ERROR_PRIVILEGE_NOT_HELD) => {
                eprintln!("skipped: this account may not create symlinks");
            }
            Err(error) => panic!("{error}"),
        }
    }
}
