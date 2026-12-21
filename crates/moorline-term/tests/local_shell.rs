//! `PtyShells` starts real programs on this machine; their output goes through the model,
//! whose replies (ConPTY asks for the cursor position first) go back to the program.

use bytes::Bytes;
use moorline_api::ssh::{PtyRequest, ShellHandle, ShellInput};
use moorline_api::term::{LocalShellSpawner, TermSize, TerminalFactory, TerminalModel};
use moorline_term::{PtyShells, WeztermTerminals};
use std::collections::BTreeMap;
use std::time::Duration;
use tokio::time::{Instant, timeout, timeout_at};

/// Shells, ConPTY and PowerShell start slowly on a busy machine.
const WAIT: Duration = Duration::from_secs(30);

fn pty(cols: u16, rows: u16) -> PtyRequest {
    PtyRequest {
        term: "xterm-256color".to_owned(),
        cols,
        rows,
        pixel_width: 0,
        pixel_height: 0,
        env: BTreeMap::new(),
    }
}

fn model(cols: u16, rows: u16) -> Box<dyn TerminalModel> {
    let size = TermSize {
        cols,
        rows,
        cell_width_px: 8,
        cell_height_px: 16,
    };
    WeztermTerminals::new().create(size, 10_000)
}

/// Feeds output to `model` (sending its replies back) until `done` holds.
async fn pump_until(
    shell: &mut ShellHandle,
    model: &mut dyn TerminalModel,
    done: impl Fn(&dyn TerminalModel) -> bool,
) {
    let deadline = Instant::now() + WAIT;
    while !done(&*model) {
        let chunk = timeout_at(deadline, shell.output.recv())
            .await
            .unwrap_or_else(|_| panic!("timed out; screen: {:?}", screen(&*model)))
            .unwrap_or_else(|| panic!("output ended; screen: {:?}", screen(&*model)));
        let reply = model.advance(&chunk);
        if !reply.is_empty() {
            shell
                .input
                .send(ShellInput::Data(Bytes::from(reply)))
                .await
                .unwrap();
        }
    }
}

async fn type_text(shell: &ShellHandle, text: &str) {
    let bytes = Bytes::copy_from_slice(text.as_bytes());
    shell.input.send(ShellInput::Data(bytes)).await.unwrap();
}

fn screen(model: &dyn TerminalModel) -> String {
    model.text_in_rows(
        -(model.scrollback_len() as i64),
        i64::from(model.size().rows),
    )
}

fn shows(pattern: &str) -> impl Fn(&dyn TerminalModel) -> bool {
    let pattern = pattern.to_owned();
    move |model| !model.search(&pattern, true, true).is_empty()
}

#[tokio::test]
async fn the_users_shell_starts_runs_a_command_and_exits() {
    let mut shell = PtyShells::new()
        .spawn(pty(100, 30), None, None)
        .await
        .unwrap();
    assert!(shell.session.is_none());
    let mut model = model(100, 30);
    pump_until(&mut shell, &mut *model, |model| {
        !screen(model).trim().is_empty()
    })
    .await;
    let marker = format!("moorline-p5-{}", std::process::id());
    type_text(&shell, &format!("echo {marker}\r")).await;
    pump_until(&mut shell, &mut *model, shows(&format!("^{marker}$"))).await;
    type_text(&shell, "exit\r").await;
    let code = timeout(WAIT, &mut shell.exit).await.unwrap().unwrap();
    assert_eq!(code, Some(0));
}

#[cfg(windows)]
const PRINT_DIR_AND_FAIL: &str = "cmd.exe /d /c \"cd & exit 3\"";
#[cfg(not(windows))]
const PRINT_DIR_AND_FAIL: &str = "sh -c 'pwd; exit 3'";

#[tokio::test]
async fn a_program_runs_in_the_given_folder_and_reports_its_exit_code() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().canonicalize().unwrap();
    let name = folder.file_name().unwrap().to_string_lossy().into_owned();
    let cwd = folder.to_string_lossy().into_owned();
    let shell = PtyShells::new();
    let mut shell = shell
        .spawn(pty(200, 30), Some(PRINT_DIR_AND_FAIL.to_owned()), Some(cwd))
        .await
        .unwrap();
    let mut model = model(200, 30);
    pump_until(&mut shell, &mut *model, shows(&regex::escape(&name))).await;
    let code = timeout(WAIT, &mut shell.exit).await.unwrap().unwrap();
    assert_eq!(code, Some(3));
}

#[cfg(windows)]
const RUN_FOREVER: &str = "ping -t 127.0.0.1";
#[cfg(not(windows))]
const RUN_FOREVER: &str = "sleep 600";

#[tokio::test]
async fn dropping_the_input_ends_the_program() {
    let shell = PtyShells::new();
    let shell = shell
        .spawn(pty(80, 24), Some(RUN_FOREVER.to_owned()), None)
        .await
        .unwrap();
    let ShellHandle {
        input,
        mut output,
        exit,
        ..
    } = shell;
    drop(input);
    let drain = tokio::spawn(async move { while output.recv().await.is_some() {} });
    timeout(WAIT, exit).await.unwrap().unwrap();
    timeout(WAIT, drain).await.unwrap().unwrap();
}

#[cfg(windows)]
const SHOW_SIZE: &str = "mode con\r";
#[cfg(not(windows))]
const SHOW_SIZE: &str = "stty size\r";

#[tokio::test]
async fn a_resize_reaches_the_program() {
    #[cfg(windows)]
    let program = Some("cmd.exe /d /q".to_owned());
    #[cfg(not(windows))]
    let program = Some("sh".to_owned());
    let mut shell = PtyShells::new()
        .spawn(pty(80, 24), program, None)
        .await
        .unwrap();
    let mut model = model(80, 24);
    pump_until(&mut shell, &mut *model, |model| {
        !screen(model).trim().is_empty()
    })
    .await;
    let resize = ShellInput::Resize {
        cols: 123,
        rows: 37,
        pixel_width: 0,
        pixel_height: 0,
    };
    shell.input.send(resize).await.unwrap();
    model.resize(TermSize {
        cols: 123,
        rows: 37,
        cell_width_px: 8,
        cell_height_px: 16,
    });
    type_text(&shell, SHOW_SIZE).await;
    pump_until(&mut shell, &mut *model, shows(r"\b123\b")).await;
    type_text(&shell, "exit\r").await;
    timeout(WAIT, &mut shell.exit).await.unwrap().unwrap();
}
