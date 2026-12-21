use super::state::{DrawState, PointerState, ShellRun};
use super::{Prompt, SearchBar, ShellState, TerminalEvent, TerminalSource};
use crate::notify::NotificationLimiter;
use crate::render::TermPalette;
use crate::shell::SharedModel;
use crate::tui::TuiOverlay;
use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, SharedString, Subscription, Task, Window,
};
use gpui_component::ActiveTheme;
use moorline_api::core::Core;
use moorline_api::term::TermSize;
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
    /// Input came since the cursor blinked last: it stays on for this beat.
    pub(super) typed_since_blink: bool,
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
        let mut view = Self::idle(core, source, model, focus_handle, cx);
        view._subscriptions = subscriptions;
        view.report_theme_colours(&TermPalette::from_theme(cx.theme()));
        if view.runtime.is_none() {
            tracing::warn!("terminal view created outside a tokio runtime: backends cannot run");
        }
        view.spawn_loops(window, cx);
        view.load_label(cx);
        view.start_shell(window, cx);
        view
    }

    /// The view before its shell, loops and subscriptions start.
    fn idle(
        core: Core,
        source: TerminalSource,
        model: SharedModel,
        focus_handle: FocusHandle,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            core,
            label: label_of(&source),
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
            wake: Arc::new(Notify::new()),
            prompt: None,
            clipboard_allowed: false,
            search: None,
            tui: TuiOverlay::default(),
            notifications: NotificationLimiter::default(),
            marked_text: None,
            focused: false,
            blink_on: true,
            typed_since_blink: false,
            _tasks: Vec::new(),
            _subscriptions: Vec::new(),
        }
    }

    /// What the view runs: a local shell or a host.
    pub fn source(&self) -> &TerminalSource {
        &self.source
    }

    /// Where the shell is: starting, running, reconnecting, ended or failed.
    pub fn state(&self) -> &ShellState {
        &self.state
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
