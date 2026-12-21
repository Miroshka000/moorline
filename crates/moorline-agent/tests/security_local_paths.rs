//! Moorline's own files on this machine are off limits to agents however a path names them
//! (docs/security/audit-r2.md, "Local paths"): every spelling of the token file is denied the way
//! the plain path is, for an upload from it and a download into its folder, and nobody is asked.
//! On Windows that covers 8.3 short names, trailing dots and spaces, case, separators, climbing
//! `..`, and the device and verbatim prefixes; elsewhere doubled separators, `.`, `..` and a
//! symlinked folder.

mod security_support;

use moorline_api::KError;
use moorline_api::agent::ToolName;
use moorline_api::paths::TOKEN_FILE_NAME;
use moorline_testkit::ScriptedApprover;
use security_support::Rig;
use serde_json::json;
use std::path::Path;

/// Ways to write the folder `dir` (absolute, as the OS gives it) on this platform.
#[cfg(windows)]
fn folder_spellings(dir: &Path, _scratch: &Path) -> Vec<String> {
    let plain = dir.to_str().expect("a UTF-8 path").to_owned();
    let slashed = plain.replace('\\', "/");
    let (drive, below) = plain.split_at(2);
    let mut spellings = vec![
        plain.clone(),
        slashed.clone(),
        plain.to_uppercase(),
        format!("{plain}."),
        format!("{plain} "),
        format!("{plain}..."),
        format!(r"{plain}\missing\.."),
        format!(r"{plain}\.\."),
        plain.replace('\\', r"\\"),
        format!(r"\\?\{plain}"),
        format!(r"\\.\{plain}"),
        format!("//?/{slashed}"),
        format!(r"\??\{plain}"),
        format!(r"{drive}{}", below.replace('\\', "/")),
    ];
    spellings.extend(short_name(&plain));
    spellings
}

#[cfg(not(windows))]
fn folder_spellings(dir: &Path, scratch: &Path) -> Vec<String> {
    let plain = dir.to_str().expect("a UTF-8 path").to_owned();
    let alias = scratch.join("alias-of-moorline");
    std::os::unix::fs::symlink(dir, &alias).expect("a symlink");
    vec![
        plain.clone(),
        plain.replace('/', "//"),
        format!("{plain}/."),
        format!("{plain}/missing/.."),
        alias.to_str().expect("a UTF-8 path").to_owned(),
    ]
}

/// The 8.3 alias of `path`, if the volume makes them (`cmd` prints the long path otherwise).
#[cfg(windows)]
fn short_name(path: &str) -> Option<String> {
    use std::os::windows::process::CommandExt;
    let output = std::process::Command::new("cmd")
        .raw_arg(format!("/D /C for %I in (\"{path}\") do @echo %~sI"))
        .output()
        .ok()?;
    let short = String::from_utf8(output.stdout).ok()?.trim().to_owned();
    (!short.is_empty() && !short.eq_ignore_ascii_case(path)).then_some(short)
}

fn separator() -> &'static str {
    if cfg!(windows) { r"\" } else { "/" }
}

#[tokio::test]
async fn every_spelling_of_moorline_files_is_denied_without_a_question() {
    let rig = Rig::new(ScriptedApprover::allowing());
    let config = std::fs::canonicalize(rig.config_dir()).expect("Moorline's config folder");
    let config = config.to_str().expect("UTF-8").trim_start_matches(r"\\?\");
    let spellings = folder_spellings(Path::new(config), rig.dirs.path());
    assert!(spellings.len() >= 5, "{spellings:?}");
    for folder in spellings {
        let token = format!("{folder}{}{TOKEN_FILE_NAME}", separator());
        let upload = json!({
            "source": {"type": "local", "path": token},
            "destination": {"type": "remote", "host": "staging", "path": "/tmp/i5-token"}
        });
        let download = json!({
            "source": {"type": "remote", "host": "staging", "path": "/etc/hostname"},
            "destination": {"type": "local", "path": format!("{folder}{}i5-new-file", separator())}
        });
        for request in [upload, download] {
            let denied = rig.call(ToolName::Transfer, request.clone()).await;
            assert!(
                matches!(denied, Err(KError::PolicyDenied(_))),
                "{request}: {denied:?}"
            );
        }
    }
    assert!(
        rig.approver.requests().is_empty(),
        "{:?}",
        rig.approver.requests()
    );
}
