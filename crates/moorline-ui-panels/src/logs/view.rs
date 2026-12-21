//! The logs panel: what it reads, reading it, and where the text goes.

use super::log_source::{LogSource, TAIL_BYTES, tail_lines};
use crate::common::{CoreRuntime, Notice, on_enter};
use gpui::{App, AppContext as _, Context, Entity, FocusHandle, Focusable, Subscription, Window};
use gpui_component::input::InputState;
use moorline_api::core::Core;
use moorline_api::ids::HostId;
use moorline_api::shell::RemotePath;
use moorline_api::ssh::{ConnectOptions, ExecRequest, SessionLease};
use moorline_api::{KError, KResult};
use rust_i18n::t;
use std::collections::BTreeMap;
use std::time::Duration;

/// A journal read may take this long before it is cut off.
const READ_TIMEOUT_SECS: u64 = 30;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
/// Output kept from `journalctl`.
const MAX_OUTPUT_BYTES: usize = 512 * 1024;

/// The last lines of a host's logs: the system journal, a unit's journal or a file. Units go to
/// `journalctl` as validated, quoted words; files are read over SFTP and cut here.
pub struct LogsPanel {
    pub(super) core: Core,
    pub(super) runtime: CoreRuntime,
    pub(super) host: HostId,
    pub(super) focus: FocusHandle,
    pub(super) source_input: Entity<InputState>,
    /// The session the last read ran on, kept for the next one.
    session: Option<SessionLease>,
    /// What is shown, and the text; `None` before the first read.
    pub(super) shown: Option<(LogSource, String)>,
    pub(super) loading: bool,
    pub(super) notice: Option<Notice>,
    /// Bumped on every read, so a slow answer never replaces a newer one.
    generation: u64,
    _subscriptions: Vec<Subscription>,
}

impl Focusable for LogsPanel {
    /// The source field: type a unit or a path, Enter reads it.
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.source_input.read(cx).focus_handle(cx)
    }
}

impl LogsPanel {
    /// The logs of `host`, starting with the system journal.
    pub fn new(core: Core, host: HostId, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let source_input = cx
            .new(|cx| InputState::new(window, cx).placeholder(t!("logs.placeholder").into_owned()));
        let subscriptions = vec![on_enter(&source_input, window, cx, |this, _, _, cx| {
            this.show_typed(cx)
        })];
        let mut panel = Self {
            core,
            runtime: CoreRuntime::current(),
            host,
            focus: cx.focus_handle(),
            source_input,
            session: None,
            shown: None,
            loading: false,
            notice: None,
            generation: 0,
            _subscriptions: subscriptions,
        };
        panel.show(LogSource::Journal, cx);
        panel
    }

    /// Reads what the field names (Enter, "Show").
    pub fn show_typed(&mut self, cx: &mut Context<Self>) {
        let typed = self.source_input.read(cx).value().to_string();
        match LogSource::parse(&typed) {
            Ok(source) => self.show(source, cx),
            Err(_) => {
                self.notice = Some(Notice::error_text(t!("logs.bad_source").into_owned()));
                cx.notify();
            }
        }
    }

    /// Reads the tail of `source` and shows it.
    pub fn show(&mut self, source: LogSource, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        self.loading = true;
        self.notice = None;
        let work = read_log(
            self.core.clone(),
            self.host,
            self.session.clone(),
            source.clone(),
        );
        self.runtime.run(cx, work, move |this, result, cx| {
            if generation != this.generation {
                return;
            }
            this.loading = false;
            match result {
                Ok((lease, text)) => {
                    this.session = Some(lease);
                    this.shown = Some((source, text));
                }
                Err(error) => this.notice = Some(Notice::error(&error)),
            }
            cx.notify();
        });
        cx.notify();
    }

    /// Reads the shown log again.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let source = self
            .shown
            .as_ref()
            .map_or(LogSource::Journal, |(source, _)| source.clone());
        self.show(source, cx);
    }

    /// The text shown, if any.
    pub fn text(&self) -> Option<&str> {
        self.shown.as_ref().map(|(_, text)| text.as_str())
    }
}

/// Connects (sharing the host's session) and reads the tail of `source`.
async fn read_log(
    core: Core,
    host: HostId,
    lease: Option<SessionLease>,
    source: LogSource,
) -> KResult<(SessionLease, String)> {
    let lease = match lease {
        Some(lease) => lease,
        None => {
            let options = ConnectOptions {
                reuse: true,
                timeout: Some(CONNECT_TIMEOUT),
                initiator: None,
            };
            core.sessions.connect(host, options).await?
        }
    };
    let text = match (&source, source.command()) {
        (LogSource::File(path), _) => read_file_tail(&core, &lease, path).await?,
        (_, Some(command)) => read_journal(&core, &lease, command?).await?,
        (_, None) => String::new(),
    };
    Ok((lease, text))
}

async fn read_journal(core: &Core, lease: &SessionLease, command: String) -> KResult<String> {
    let request = ExecRequest {
        command,
        cwd: None,
        env: BTreeMap::new(),
        stdin: None,
        timeout_secs: Some(READ_TIMEOUT_SECS),
        pty: false,
        max_output_bytes: Some(MAX_OUTPUT_BYTES),
    };
    let output = core.sessions.exec(lease.id, request).await?;
    if output.exit_code == Some(0) {
        return Ok(output.stdout.trim_end().to_owned());
    }
    let detail = if output.stderr.trim().is_empty() {
        format!("exit {:?}", output.exit_code)
    } else {
        output.stderr.trim().to_owned()
    };
    Err(KError::Remote(detail))
}

async fn read_file_tail(core: &Core, lease: &SessionLease, path: &RemotePath) -> KResult<String> {
    let fs = core.fs.fs(lease.id).await?;
    let size = fs.stat(path.as_str()).await?.size;
    let offset = size.saturating_sub(TAIL_BYTES);
    let bytes = fs.read_range(path.as_str(), offset, size - offset).await?;
    Ok(tail_lines(&bytes, offset))
}
