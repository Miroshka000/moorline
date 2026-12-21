use super::*;
use moorline_api::KError;
use moorline_api::agent::LocalPathKind;
use std::path::{Path, PathBuf};

fn text(path: &Path) -> String {
    canonical_or_lexical(path).remove(0)
}

fn canonical(path: &Path) -> LocalPath {
    canonicalize_local(path.to_str().unwrap(), &MoorlinePaths::default()).unwrap()
}

/// A link at `link` to the folder `target`: a junction on Windows (no privilege needed), a
/// symlink elsewhere.
fn link_folder(target: &Path, link: &Path) {
    #[cfg(windows)]
    {
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .output()
            .unwrap()
            .status;
        assert!(status.success(), "mklink /J");
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
}

#[test]
fn relative_and_empty_paths_are_refused() {
    let moorline = MoorlinePaths::default();
    for raw in ["relative/x", "", "~someone/x", "a\0b"] {
        let result = canonicalize_local(raw, &moorline).map_err(KError::from);
        assert!(
            matches!(result, Err(KError::Invalid(_))),
            "{raw:?}: {result:?}"
        );
    }
    #[cfg(windows)]
    for raw in [r"C:relative", r"\no-drive"] {
        let result = canonicalize_local(raw, &moorline).map_err(KError::from);
        assert!(
            matches!(result, Err(KError::Invalid(_))),
            "{raw:?}: {result:?}"
        );
    }
}

#[test]
fn a_missing_file_gets_the_real_path_of_its_folder() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    let base = text(dir.path());
    let new_file = canonical(&dir.path().join("sub").join("new.txt"));
    assert_eq!(new_file.path, format!("{base}/sub/new.txt"));
    assert_eq!(new_file.kind, LocalPathKind::Regular);
    assert!(!new_file.is_dir);
    let dotted = canonical(&dir.path().join("sub").join("..").join("other"));
    assert_eq!(dotted.path, format!("{base}/other"));
    assert!(canonical(&dir.path().join("sub")).is_dir);
}

#[test]
fn links_and_junctions_into_moorline_folders_are_moorline() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("moorline");
    std::fs::create_dir(&app).unwrap();
    std::fs::write(app.join("vault.sqlite"), b"x").unwrap();
    let link = dir.path().join("innocent");
    link_folder(&app, &link);
    let moorline = MoorlinePaths::new(std::slice::from_ref(&app), &[]);
    let through_link = link.join("vault.sqlite");
    let found = canonicalize_local(through_link.to_str().unwrap(), &moorline).unwrap();
    assert_eq!(found.kind, LocalPathKind::Moorline, "{found:?}");
    assert_eq!(found.path, format!("{}/vault.sqlite", text(&app)));

    let upload = canonicalize_local(dir.path().to_str().unwrap(), &moorline).unwrap();
    let entries = walk_local(&upload, &moorline, 100).unwrap();
    let link_entry = entries
        .iter()
        .find(|e| e.path.ends_with("/innocent"))
        .expect("the link is listed");
    assert_eq!(link_entry.kind, LocalPathKind::Moorline);
    assert!(
        !entries
            .iter()
            .any(|e| e.path.ends_with("/innocent/vault.sqlite")),
        "links are not followed: {entries:?}"
    );
    assert!(
        entries.iter().any(
            |e| e.path.ends_with("/moorline/vault.sqlite") && e.kind == LocalPathKind::Moorline
        )
    );
}

#[test]
fn a_moorline_folder_created_after_start_is_known_by_its_real_path() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("real");
    std::fs::create_dir(&real).unwrap();
    let link = dir.path().join("link");
    link_folder(&real, &link);
    let moorline = MoorlinePaths::new(&[link.join("config")], &[]);
    let token = real.join("config").join("agent.token");
    std::fs::create_dir(real.join("config")).unwrap();
    std::fs::write(&token, b"x").unwrap();
    let found = canonicalize_local(token.to_str().unwrap(), &moorline).unwrap();
    assert_eq!(found.kind, LocalPathKind::Moorline, "{found:?}");
}

#[test]
fn links_out_of_an_uploaded_folder_are_special() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("proj");
    let keys = dir.path().join("keys");
    std::fs::create_dir_all(project.join("src")).unwrap();
    std::fs::create_dir(&keys).unwrap();
    link_folder(&keys, &project.join("outward"));
    link_folder(&project.join("src"), &project.join("inward"));
    let local = canonical(&project);
    let entries = walk_local(&local, &MoorlinePaths::default(), 100).unwrap();
    let kind = |name: &str| {
        entries
            .iter()
            .find(|e| e.path.ends_with(name))
            .map(|e| e.kind)
    };
    assert_eq!(kind("/outward"), Some(LocalPathKind::Special));
    assert_eq!(kind("/inward"), Some(LocalPathKind::Regular));
}

#[test]
fn walking_lists_nested_files_with_canonical_paths_and_stops_at_the_limit() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("proj");
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src").join("main.rs"), b"fn main() {}").unwrap();
    std::fs::write(root.join(".env"), b"TOKEN=x").unwrap();
    let local = canonical(&root);
    let entries = walk_local(&local, &MoorlinePaths::default(), 100).unwrap();
    let mut paths: Vec<&str> = entries.iter().map(|e| e.path.as_str()).collect();
    paths.sort_unstable();
    let base = text(&root);
    assert_eq!(
        paths,
        [
            format!("{base}/.env"),
            format!("{base}/src"),
            format!("{base}/src/main.rs")
        ]
    );
    let too_many = walk_local(&local, &MoorlinePaths::default(), 2).map_err(KError::from);
    assert!(matches!(too_many, Err(KError::Invalid(_))));
}

#[cfg(unix)]
#[test]
fn device_and_kernel_paths_are_special() {
    for raw in ["/dev/sda", "/proc/1/environ", "/sys/kernel"] {
        let path = canonicalize_local(raw, &MoorlinePaths::default()).unwrap();
        assert_eq!(path.kind, LocalPathKind::Special, "{raw}");
    }
}

#[cfg(windows)]
#[test]
fn unc_streams_and_device_names_are_special_and_never_resolved() {
    let moorline = MoorlinePaths::default();
    let unc = canonicalize_local(r"\\moorline-test-server\share\x.txt", &moorline).unwrap();
    assert_eq!(
        (unc.path.as_str(), unc.kind),
        ("//moorline-test-server/share/x.txt", LocalPathKind::Special)
    );
    for raw in [
        r"C:\Windows\win.ini:hidden",
        r"\\.\PhysicalDrive0",
        r"\\?\C:\Windows",
        r"C:\Users\Public\NUL",
    ] {
        let path = canonicalize_local(raw, &moorline).unwrap();
        assert_eq!(path.kind, LocalPathKind::Special, "{raw}");
    }
}

#[cfg(windows)]
#[test]
fn existing_folders_get_their_case_from_the_disk() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("CaseDir")).unwrap();
    let typed = dir.path().join("casedir").join("New.txt");
    let found = canonical(&typed);
    assert!(found.path.ends_with("/CaseDir/New.txt"), "{}", found.path);
    let moorline = MoorlinePaths::new(&[dir.path().join("CASEDIR")], &[]);
    let inside = canonicalize_local(typed.to_str().unwrap(), &moorline).unwrap();
    assert_eq!(inside.kind, LocalPathKind::Moorline);
}

#[test]
fn home_is_expanded() {
    let home = dirs::home_dir().unwrap();
    let found = canonicalize_local("~", &MoorlinePaths::default()).unwrap();
    assert_eq!(found.path, text(&home));
    let below: PathBuf = home.join("moorline-test-missing").join("x");
    let tilde = canonicalize_local("~/moorline-test-missing/x", &MoorlinePaths::default()).unwrap();
    assert_eq!(tilde.path, text(&below).replace('\\', "/"));
}

mod special;
