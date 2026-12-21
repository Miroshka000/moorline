//! The logs panel: what it reads, reading it, and where the text goes.

use super::log_source::LogSource;
use super::read::read_log;
use crate::common::{CoreRuntime, Notice, on_enter};
use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, ScrollHandle, Subscription,
    Window,
};
use gpui_component::input::InputState;
use moorline_api::core::Core;
use moorline_api::ids::HostId;
use moorline_api::ssh::SessionLease;
use rust_i18n::t;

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
    pub(super) scroll: ScrollHandle,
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
            scroll: ScrollHandle::new(),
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
                    // The newest lines are the ones to read.
                    this.scroll.scroll_to_bottom();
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
