//! Windows paths the agent may not have canonicalized: UNC and device paths (touching them would
//! reach the network or a device), alternate data streams and DOS device names. Pure text
//! checks, so they are tested on every platform; only Windows applies them.

use std::path::{Component, Path, PathBuf};

/// Names Win32 maps to devices in any folder and with any extension.
const DOS_DEVICES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM0", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7",
    "COM8", "COM9", "COM¹", "COM²", "COM³", "LPT0", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6",
    "LPT7", "LPT8", "LPT9", "LPT¹", "LPT²", "LPT³", "CONIN$", "CONOUT$",
];

/// A UNC (`\\server\share`) or device (`\\.\`, `\\?\`, `\??\`) path, a stream (`file:name`) or a
/// DOS device name (`NUL`, `COM1.txt`): `LocalPathKind::Special`, left untouched.
pub fn is_windows_special(path: &str) -> bool {
    let slashed = path.replace('\\', "/");
    if slashed.starts_with("//") || slashed.starts_with("/??/") {
        return true;
    }
    let rest = match slashed.as_bytes() {
        [drive, b':', ..] if drive.is_ascii_alphabetic() => &slashed[2..],
        _ => slashed.as_str(),
    };
    rest.contains(':') || rest.split('/').any(is_dos_device)
}

fn is_dos_device(component: &str) -> bool {
    let stem = component.split('.').next().unwrap_or(component);
    let stem = stem.trim_end_matches(' ').to_uppercase();
    DOS_DEVICES.contains(&stem.as_str())
}

/// `path` as Win32 reads it: `.` and `..` resolved by text, trailing dots and spaces dropped
/// from each name (`.ssh.` is `.ssh`). `None` for a name of only dots and spaces (`...`).
pub fn windows_lexical(path: &Path) -> Option<PathBuf> {
    let mut normal = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(_) | Component::RootDir => normal.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                normal.pop();
            }
            Component::Normal(name) => {
                let name = name.to_str()?;
                let trimmed = name.trim_end_matches(['.', ' ']);
                if trimmed.is_empty() {
                    return None;
                }
                normal.push(trimmed);
            }
        }
    }
    Some(normal)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unc_device_stream_and_dos_names_are_special() {
        for path in [
            r"\\server\share\x.txt",
            "//server/share/x",
            r"\\.\PhysicalDrive0",
            r"\\?\C:\Users\me\.ssh\id_ed25519",
            r"\??\C:\x",
            r"C:\Users\me\report.txt:hidden",
            r"C:\Users\me\file::$DATA",
            r"C:\Users\me\NUL",
            r"C:\Users\me\com1.txt",
            r"C:\Users\me\con .log",
        ] {
            assert!(is_windows_special(path), "{path}");
        }
        for path in [
            r"C:\Users\me\report.txt",
            "C:/Users/me/console.log",
            r"D:\data\nullable.json",
        ] {
            assert!(!is_windows_special(path), "{path}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn win32_drops_trailing_dots_and_spaces() {
        let path = windows_lexical(Path::new(r"C:\Users\me\.ssh.\id_rsa ")).unwrap();
        assert_eq!(path, Path::new(r"C:\Users\me\.ssh\id_rsa"));
        let up = windows_lexical(Path::new(r"C:\Users\me\x\..\..\me\.env")).unwrap();
        assert_eq!(up, Path::new(r"C:\Users\me\.env"));
        assert!(windows_lexical(Path::new(r"C:\Users\...\x")).is_none());
    }
}
