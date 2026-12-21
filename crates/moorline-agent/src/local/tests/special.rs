//! Moorline's files stay off limits by any spelling: a stream, a verbatim or device prefix, a
//! UNC path back to this machine; and names a download brings from a host are read the way
//! Win32 reads them.

use super::super::*;
use super::text;
use moorline_api::agent::LocalPathKind;
#[cfg(windows)]
use std::path::Path;
use std::path::PathBuf;

/// A Moorline config folder with its secrets, inside a temporary folder.
struct Setup {
    _dir: tempfile::TempDir,
    base: PathBuf,
    config: PathBuf,
    moorline: MoorlinePaths,
}

fn setup() -> Setup {
    let dir = tempfile::tempdir().unwrap();
    let base = PathBuf::from(text(dir.path()));
    let config = base.join("config");
    std::fs::create_dir(&config).unwrap();
    for name in ["agent.token", "app_path", "vault.sqlite"] {
        std::fs::write(config.join(name), b"x").unwrap();
    }
    let exe = base.join("moorline.exe");
    std::fs::write(&exe, b"MZ").unwrap();
    let moorline = MoorlinePaths::new(std::slice::from_ref(&config), &[exe]);
    Setup {
        _dir: dir,
        base,
        config,
        moorline,
    }
}

#[cfg(windows)]
fn kind(raw: &str, moorline: &MoorlinePaths) -> LocalPathKind {
    canonicalize_local(raw, moorline).unwrap().kind
}

/// `path` with `\` separators and no drive (`\Users\me\…`).
#[cfg(windows)]
fn below_drive(path: &Path) -> String {
    let text = text(path).replace('/', "\\");
    text.get(2..).unwrap_or(&text).to_owned()
}

#[cfg(windows)]
#[test]
fn streams_and_prefixes_do_not_hide_moorline_files() {
    let s = setup();
    let config = text(&s.config).replace('/', "\\");
    let exe = text(&s.base.join("moorline.exe")).replace('/', "\\");
    for raw in [
        format!(r"{config}\agent.token::$DATA"),
        format!(r"{config}\app_path::$DATA"),
        format!(r"{config}\app_path:hidden"),
        format!(r"{config}:x:$INDEX_ALLOCATION\vault.sqlite"),
        format!(r"\\?\{config}\app_path"),
        format!(r"\??\{config}\app_path"),
        format!(r"\\.\{config}\agent.token"),
        format!(r"//?/{}/agent.token", text(&s.config)),
        format!(r"\\?\{config}\NUL"),
        format!(r"\\?\{exe}"),
        format!(r"\\localhost\C$\{}\agent.token", below_drive(&s.config)),
        format!(
            r"\\?\UNC\127.0.0.1\c$\{}\vault.sqlite",
            below_drive(&s.config)
        ),
        format!(r"\\?\Volume{{0b1c2d3e}}{}\app_path", below_drive(&s.config)),
    ] {
        assert_eq!(kind(&raw, &s.moorline), LocalPathKind::Moorline, "{raw}");
    }
    let other = text(&s.base.join("report.txt")).replace('/', "\\");
    for raw in [
        format!("{other}:hidden"),
        format!(r"\\?\{other}"),
        r"\\moorline-test-server\share\x".to_owned(),
    ] {
        assert_eq!(kind(&raw, &s.moorline), LocalPathKind::Special, "{raw}");
    }
}

#[cfg(windows)]
#[test]
fn a_verbatim_path_through_a_junction_is_still_moorline() {
    let s = setup();
    let backslashed = |path: &Path| PathBuf::from(text(path).replace('/', "\\"));
    let link = backslashed(&s.base.join("innocent"));
    super::link_folder(&backslashed(&s.config), &link);
    let raw = format!(r"\\?\{}\agent.token", link.display());
    assert_eq!(kind(&raw, &s.moorline), LocalPathKind::Moorline, "{raw}");
}

#[cfg(windows)]
#[test]
fn names_from_a_host_are_read_the_way_win32_reads_them() {
    let s = setup();
    let download = text(&s.base.join("dl"));
    let climb = new_local_path(&download, r"/..\config\agent.token", &s.moorline);
    assert_eq!(climb.kind, LocalPathKind::Moorline, "{climb:?}");
    let out = new_local_path(&download, r"/..\elsewhere\x.txt", &s.moorline);
    assert_eq!(out.kind, LocalPathKind::Special, "{out:?}");
    let dotted = new_local_path(&download, "/.ssh./id_rsa", &s.moorline);
    assert_eq!(dotted.path, format!("{download}/.ssh/id_rsa"));
    for name in ["/x:stream", "/COM1", "/nul.txt"] {
        let path = new_local_path(&download, name, &s.moorline);
        assert_eq!(path.kind, LocalPathKind::Special, "{name}");
    }
    let plain = new_local_path(&download, "/src/main.rs", &s.moorline);
    assert_eq!(plain.kind, LocalPathKind::Regular);
}

#[test]
fn new_paths_inside_moorline_folders_are_moorline() {
    let s = setup();
    let inside = new_local_path(&text(&s.config), "/profiles/x.toml", &s.moorline);
    assert_eq!(inside.kind, LocalPathKind::Moorline);
    let plain = new_local_path(&text(&s.base), "/dl/x.txt", &s.moorline);
    assert_eq!(plain.kind, LocalPathKind::Regular);
}
