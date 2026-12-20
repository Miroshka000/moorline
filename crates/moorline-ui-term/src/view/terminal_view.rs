use super::state::{DrawState, PointerState, ShellRun};
use super::{Prompt, SearchBar, ShellState, TerminalEvent, TerminalSource};
use crate::notify::NotificationLimiter;
use crate::paste::PasteText;
use crate::shell::SharedModel;
use crate::tui::TuiOverlay;
use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, SharedString, Subscription, Task, Window,
};
use moorline_api::core::Core;
use moorline_api::ids::SessionId;
use moorline_api::term::{TermSize, TuiProfile};
use rust_i18n::t;
use std::sync::Arc;
use tokio::runtime::Handle;
use tokio::sync::Notify;

/// Grid a terminal has before its first layout.
const INITIAL_SIZE: TermSize = TermSize {
    cols: 80,
    rows: 24,
    cell_width_px: 8,
    cell_height_px: 16,
};

/// The gpui view of one terminal: renders its model and runs the shell behind it.
///
/// Create it with `cx.new(|cx| TerminalView::new(core, source, window, cx))` inside a tokio
/// runtime context. It emits [`TerminalEvent`]s.
pub struct TerminalView {
    pub(super) core: Core,
    pub(super) source: TerminalSource,
    pub(super) runtime: Option<Handle>,
    pub(super) focus_handle: FocusHandle,
    /// Focus of the primary button of a question the user asked for (paste, link).
    pub(super) prompt_focus: FocusHandle,
    pub(super) model: SharedModel,
    pub(super) state: ShellState,
    pub(super) shell: ShellRun,
    pub(super) draw: DrawState,
    pub(super) pointer: PointerState,
    pub(super) title: String,
    pub(super) cwd: Option<String>,
    /// Our own name for the terminal (host label), trusted unlike the remote title.
    pub(super) label: SharedString,
    /// Signalled by the output task after each batch.
    pub(super) wake: Arc<Notify>,
    pub(super) prompt: Option<Prompt>,
    /// The user allowed clipboard writes for this terminal.
    pub(super) clipboard_allowed: bool,
    pub(super) search: Option<SearchBar>,
    pub(super) tui: TuiOverlay,
    pub(super) notifications: NotificationLimiter,
    /// IME composition shown at the cursor.
    pub(super) marked_text: Option<String>,
    pub(super) focused: bool,
    pub(super) blink_on: bool,
    pub(super) _tasks: Vec<Task<()>>,
    pub(super) _subscriptions: Vec<Subscription>,
}

impl TerminalView {
    /// Starts the shell of `source` and shows it.
    pub fn new(
        core: Core,
        source: TerminalSource,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let scrollback =
            usize::try_from(core.settings.get().scrollback_lines).unwrap_or(usize::MAX);
        let model = SharedModel::new(core.terminals.create(INITIAL_SIZE, scrollback));
        let focus_handle = cx.focus_handle();
        let subscriptions = vec![
            cx.on_focus(&focus_handle, window, |this, window, cx| {
                this.focus_changed(true, window, cx);
            }),
            cx.on_blur(&focus_handle, window, |this, window, cx| {
                this.focus_changed(false, window, cx);
            }),
        ];
        let label = label_of(&source);
        let mut view = Self {
            core,
            source,
            runtime: Handle::try_current().ok(),
            focus_handle,
            prompt_focus: cx.focus_handle(),
            model,
            state: ShellState::Starting,
            shell: ShellRun::default(),
            draw: DrawState::default(),
            pointer: PointerState::default(),
            title: String::new(),
            cwd: None,
            label,
            wake: Arc::new(Notify::new()),
            prompt: None,
            clipboard_allowed: false,
            search: None,
            tui: TuiOverlay::default(),
            notifications: NotificationLimiter::default(),
            marked_text: None,
            focused: false,
            blink_on: true,
            _tasks: Vec::new(),
            _subscriptions: subscriptions,
        };
        if view.runtime.is_none() {
            tracing::warn!("terminal view created outside a tokio runtime: backends cannot run");
        }
        view.spawn_loops(window, cx);
        view.load_label(cx);
        view.start_shell(window, cx);
        view
    }

    pub fn source(&self) -> &TerminalSource {
        &self.source
    }

    pub fn state(&self) -> &ShellState {
        &self.state
    }

    /// The title the remote set (remote text).
    pub fn title(&self) -> &str {
        &self.title
    }

    /// The shell's directory from OSC 7.
    pub fn working_directory(&self) -> Option<&str> {
        self.cwd.as_deref()
    }

    /// The SSH session of a remote terminal.
    pub fn session(&self) -> Option<SessionId> {
        self.shell.lease.as_ref().map(|lease| lease.id)
    }

    /// The text of the visible rows, one line each.
    pub fn screen_text(&self) -> String {
        let model = self.model.lock();
        let rows = i64::from(model.size().rows);
        model.text_in_rows(0, rows - 1)
    }

    /// Lines in the scrollback above the screen.
    pub fn scrollback_len(&self) -> usize {
        self.model.lock().scrollback_len()
    }

    /// Lines the view is scrolled up from the live screen.
    pub fn scroll_offset(&self) -> usize {
        self.model.lock().scroll_offset()
    }

    /// Scrolls to `offset` lines above the live screen (0 = live).
    pub fn scroll_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        let mut model = self.model.lock();
        let offset = offset.min(model.scrollback_len());
        if offset != model.scroll_offset() {
            model.scroll_to(offset);
            cx.notify();
        }
    }

    /// The TUI button profile shown over a full-screen app, if any.
    pub fn tui_profile(&self) -> Option<&TuiProfile> {
        self.tui.profile()
    }

    /// Types `text` into the shell as a paste (bracketed when the shell asked for it), e.g. a
    /// snippet. It does not ask about line breaks: the caller chose the text.
    pub fn send_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.write_paste(&PasteText::new(text), cx);
    }

    /// Starts the shell again after it ended or failed to start.
    pub fn reopen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(
            self.state,
            ShellState::Exited { .. } | ShellState::Failed { .. }
        ) {
            self.start_shell(window, cx);
        }
    }

    pub(super) fn set_state(&mut self, state: ShellState, cx: &mut Context<Self>) {
        if self.state != state {
            self.state = state.clone();
            cx.emit(TerminalEvent::StateChanged(state));
            cx.notify();
        }
    }
}

/// Our name for a terminal until the host's label arrives.
fn label_of(source: &TerminalSource) -> SharedString {
    let label = match source {
        TerminalSource::Local { .. } => t!("label.local"),
        TerminalSource::Host(_) => t!("label.host"),
    };
    SharedString::from(label.to_string())
}

impl EventEmitter<TerminalEvent> for TerminalView {}

impl Focusable for TerminalView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}
