//! End to end on testenv: the system `ssh` client in a local pty (`PtyShells`) logs into
//! `target-a`; the remote bash, `ls`, `busybox vi` and `stty` talk to the model, and the model's
//! replies and the TUI profile's buttons travel back the same way.
//!
//! `MOORLINE_TESTENV_PROJECT=moorline cargo test -p moorline-term --test testenv -- --ignored`

use bytes::Bytes;
use moorline_api::ssh::{PtyRequest, ShellHandle, ShellInput};
use moorline_api::term::{
    Key, LocalShellSpawner, Modifiers, TermColor, TermEvent, TermSize, TerminalFactory,
    TerminalModel, TuiButton, TuiProfiles,
};
use moorline_term::{PtyShells, TuiProfileSet, WeztermTerminals, parse_keys};
use moorline_testkit::env::{Server, TestEnv, TestKey, USER};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::time::{Instant, timeout, timeout_at};

const WAIT: Duration = Duration::from_secs(30);
const COLS: u16 = 100;
const ROWS: u16 = 30;

/// Owner-only copies of the test key, a known_hosts with `target-a`'s fixed key and an empty
/// client config, so nothing of the user's `~/.ssh` takes part.
struct SshFiles {
    _dir: tempfile::TempDir,
    key: PathBuf,
    known_hosts: PathBuf,
    config: PathBuf,
}

fn ssh_files(env: &TestEnv) -> SshFiles {
    let dir = tempfile::tempdir().unwrap();
    let key = dir.path().join("id_ed25519");
    std::fs::copy(env.key_path(TestKey::Ed25519), &key).unwrap();
    owner_only(&key);
    let host_key = env.host_key(Server::TargetA).unwrap();
    let mut fields = host_key.split_whitespace();
    let (kind, blob) = (fields.next().unwrap(), fields.next().unwrap());
    let port = env.port(Server::TargetA);
    let known_hosts = dir.path().join("known_hosts");
    std::fs::write(
        &known_hosts,
        format!("[{}]:{port} {kind} {blob}\n", env.host),
    )
    .unwrap();
    let config = dir.path().join("config");
    std::fs::write(&config, "").unwrap();
    SshFiles {
        _dir: dir,
        key,
        known_hosts,
        config,
    }
}

#[cfg(unix)]
fn owner_only(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
}

#[cfg(windows)]
fn owner_only(path: &Path) {
    let user = std::env::var("USERNAME").unwrap();
    let status = std::process::Command::new("icacls")
        .arg(path)
        .args(["/inheritance:r", "/grant:r", &format!("{user}:F")])
        .stdout(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(status.success());
}

/// Windows' own OpenSSH works in ConPTY; elsewhere `ssh` from PATH.
fn ssh_program() -> String {
    if cfg!(windows)
        && let Ok(root) = std::env::var("SystemRoot")
    {
        let path = Path::new(&root).join(r"System32\OpenSSH\ssh.exe");
        if path.is_file() {
            return path.to_string_lossy().into_owned();
        }
    }
    "ssh".to_owned()
}

fn ssh_command(env: &TestEnv, files: &SshFiles) -> String {
    let quoted = |path: &Path| format!("\"{}\"", path.display());
    format!(
        "{} -tt -F {} -i {} -p {} -o IdentitiesOnly=yes -o BatchMode=yes \
         -o StrictHostKeyChecking=yes -o UserKnownHostsFile={} -o LogLevel=ERROR {USER}@{}",
        quoted(Path::new(&ssh_program())),
        quoted(&files.config),
        quoted(&files.key),
        env.port(Server::TargetA),
        quoted(&files.known_hosts),
        env.host,
    )
}

struct Session {
    shell: ShellHandle,
    model: Box<dyn TerminalModel>,
    events: Vec<TermEvent>,
}

impl Session {
    async fn open(env: &TestEnv, files: &SshFiles) -> Self {
        let pty = PtyRequest {
            term: "xterm-256color".to_owned(),
            cols: COLS,
            rows: ROWS,
            pixel_width: 0,
            pixel_height: 0,
            env: BTreeMap::new(),
        };
        let shell = PtyShells::new()
            .spawn(pty, Some(ssh_command(env, files)), None)
            .await
            .unwrap();
        let size = TermSize {
            cols: COLS,
            rows: ROWS,
            cell_width_px: 8,
            cell_height_px: 16,
        };
        let model = WeztermTerminals::new().create(size, 10_000);
        Self {
            shell,
            model,
            events: Vec::new(),
        }
    }

    fn screen(&self) -> String {
        let model = &*self.model;
        model.text_in_rows(-(model.scrollback_len() as i64), i64::from(ROWS))
    }

    fn shows(&self, pattern: &str) -> bool {
        !self.model.search(pattern, true, true).is_empty()
    }

    /// Feeds output to the model, answering its replies, until `done` holds.
    async fn until(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
        let deadline = Instant::now() + WAIT;
        while !done(self) {
            let chunk = timeout_at(deadline, self.shell.output.recv())
                .await
                .unwrap_or_else(|_| panic!("waiting for {what}: {}", self.screen()))
                .unwrap_or_else(|| panic!("ssh ended waiting for {what}: {}", self.screen()));
            let reply = self.model.advance(&chunk);
            self.events.extend(self.model.take_events());
            if !reply.is_empty() {
                self.send(reply).await;
            }
        }
    }

    async fn send(&self, bytes: Vec<u8>) {
        self.shell
            .input
            .send(ShellInput::Data(Bytes::from(bytes)))
            .await
            .unwrap();
    }

    async fn run(&mut self, command: &str, expect: &str) {
        self.send(format!("{command}\r").into_bytes()).await;
        self.until(expect, |s| s.shows(expect)).await;
    }
}

#[tokio::test]
#[ignore = "needs testenv"]
async fn remote_shell_through_ssh_in_a_local_pty() {
    let env = TestEnv::from_env();
    env.wait_ready(WAIT).await.unwrap();
    let files = ssh_files(&env);
    let mut s = Session::open(&env, &files).await;
    s.until("the prompt", |s| s.shows(r"tester@target-a:~\$"))
        .await;
    assert!(
        s.model.title().contains("tester@target-a"),
        "Debian's prompt sets the title"
    );

    // A cursor position report answered by the model reaches `read` on the server.
    let cpr = r#"printf '\033[6n'; IFS='[;' read -rs -d R _ row col; echo "cpr=$row:$col""#;
    s.run(cpr, r"^cpr=\d+:1$").await;

    s.run("ls --color=auto -d /etc /usr", r"^/etc +/usr$").await;
    let found = s.model.search(r"^/etc +/usr$", true, true);
    let row = found.last().unwrap().start.row;
    let line = s
        .model
        .visible_lines()
        .into_iter()
        .find(|l| l.row == row)
        .unwrap();
    let usr = line
        .runs
        .iter()
        .find(|run| run.text.contains("/usr"))
        .unwrap();
    assert_eq!((usr.fg, usr.attrs.bold), (TermColor::Indexed(4), true));

    edit_with_vi_buttons(&env, &mut s).await;

    let resize = ShellInput::Resize {
        cols: 123,
        rows: 37,
        pixel_width: 0,
        pixel_height: 0,
    };
    s.shell.input.send(resize).await.unwrap();
    s.run("stty size", r"^37 123$").await;

    s.send(b"exit\r".to_vec()).await;
    let code = timeout(WAIT, &mut s.shell.exit).await.unwrap().unwrap();
    assert_eq!(code, Some(0));
}

/// After a bare Escape, apps that read escape sequences greedily (busybox `vi`) need the next
/// key to come separately: sent in one write, `Esc :wq Enter` is dropped as one unknown sequence.
/// See docs/interface-requests/P5.md.
const ESC_PAUSE: Duration = Duration::from_millis(150);

/// Sends a button key by key, pausing after a bare Escape, as a view would.
async fn press(s: &Session, button: &TuiButton) {
    for (key, mods) in parse_keys(&button.keys).unwrap() {
        s.send(s.model.encode_key(&key, mods)).await;
        if key == Key::Escape && mods == Modifiers::default() {
            tokio::time::sleep(ESC_PAUSE).await;
        }
    }
}

/// `busybox vi` comes up on the alternate screen; the command read off the prompt picks the
/// vim profile, and its "save and quit" button writes the file.
async fn edit_with_vi_buttons(env: &TestEnv, s: &mut Session) {
    let path = format!("/tmp/p5-{}.txt", uuid_like());
    s.events.clear();
    s.send(format!("busybox vi {path}\r").into_bytes()).await;
    s.until("vi", |s| s.model.is_alt_screen()).await;
    let command = s.events.iter().find_map(|event| match event {
        TermEvent::CommandStarted { command } => command.clone(),
        _ => None,
    });
    assert_eq!(
        command.as_deref(),
        Some(format!("busybox vi {path}").as_str())
    );
    let profiles = TuiProfileSet::builtin();
    let profile = profiles
        .active_profile(command.as_deref(), &s.model.title(), true)
        .unwrap();
    assert_eq!(profile.name, "vim");
    s.send(b"ihello from p5".to_vec()).await;
    s.until("the typed text", |s| s.shows("hello from p5"))
        .await;
    let save_and_quit = profile
        .buttons
        .iter()
        .find(|button| button.keys == "Esc :wq Enter")
        .unwrap();
    let whole = profiles.encode_button(&*s.model, save_and_quit).unwrap();
    assert_eq!(whole, b"\x1b:wq\r");
    press(s, save_and_quit).await;
    s.until("vi to quit", |s| !s.model.is_alt_screen()).await;
    let content = env
        .compose_exec(Server::TargetA, &["cat", &path])
        .await
        .unwrap();
    env.compose_exec(Server::TargetA, &["rm", "-f", &path])
        .await
        .unwrap();
    assert_eq!(content, "hello from p5\n");
}

fn uuid_like() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    format!("{}-{nanos}", std::process::id())
}
