use super::{ShellLink, TermStyle, TerminalTarget, line_runs, lock_model, terminal_key};
use crate::prefs::Prefs;
use crate::services::{EventHub, HubEvent, Services};
use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, InteractiveElement, IntoElement,
    KeyDownEvent, ParentElement, Render, StatefulInteractiveElement, Styled, StyledText,
    Subscription, Task, Window, actions, div, font, prelude::FluentBuilder as _, px,
};
use gpui_component::{ActiveTheme as _, v_flex};
use moorline_api::event::{CoreEvent, SessionState};
use moorline_api::ids::SessionId;
use moorline_api::ssh::ShellInput;
use moorline_api::term::{Key, Modifiers, TermSize};
use rust_i18n::t;

/// Key context of a terminal pane: Tab belongs to the shell here, not to focus navigation.
pub const TERMINAL_CONTEXT: &str = "MoorlineTerminal";

/// The size of every stand-in terminal until the real view (moorline-ui-term) measures its pane.
const STAND_IN_SIZE: TermSize = TermSize {
    cols: 120,
    rows: 32,
    cell_width_px: 8,
    cell_height_px: 17,
};
/// Line height relative to the terminal font size.
const LINE_HEIGHT: f32 = 1.35;

actions!(
    moorline_terminal,
    [
        /// Tab, typed into the shell.
        SendTab,
        /// Shift+Tab, typed into the shell.
        SendBackTab
    ]
);

/// Where a pane's shell is.
#[derive(Debug, Clone, PartialEq)]
pub enum PaneState {
    Opening,
    Live,
    /// The shell ended, with its exit status when it had one.
    Ended(Option<i32>),
    Failed(String),
}

/// The pane changed what its tab shows (state, title, session).
#[derive(Debug, Clone)]
pub struct PaneChanged;

/// A terminal pane: a shell on a host or this machine drawn from its terminal model.
///
/// Stand-in for the `moorline-ui-term` view (P8), which is wired in round 2; this one draws the
/// visible lines with colors and the cursor, and types keys into the shell.
pub struct TerminalPane {
    target: TerminalTarget,
    title: String,
    state: PaneState,
    link: Option<ShellLink>,
    session_state: Option<SessionState>,
    focus: FocusHandle,
    _opening: Task<()>,
    _redraw: Option<Task<()>>,
    _events: Subscription,
}

impl EventEmitter<PaneChanged> for TerminalPane {}

impl Focusable for TerminalPane {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl TerminalPane {
    /// Opens the shell of `target` and shows it; `title` names the tab until the host loads.
    pub fn new(
        target: TerminalTarget,
        title: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let core = Services::core(cx);
        let scrollback =
            usize::try_from(Prefs::settings(cx).scrollback_lines).unwrap_or(usize::MAX);
        let opening_target = target.clone();
        let open = Services::call(
            cx,
            ShellLink::open(core, opening_target, STAND_IN_SIZE, scrollback),
        );
        let opening = cx.spawn_in(window, async move |this, cx| {
            let result = open.await;
            let _gone = this.update(cx, |this, cx| this.attach(result, cx));
        });
        let hub = Services::global(cx).events.clone();
        let events = cx.subscribe(
            &hub,
            |this, _: gpui::Entity<EventHub>, event: &HubEvent, cx| {
                this.on_core_event(event, cx);
            },
        );
        Self {
            target,
            title,
            state: PaneState::Opening,
            link: None,
            session_state: None,
            focus: cx.focus_handle(),
            _opening: opening,
            _redraw: None,
            _events: events,
        }
    }

    /// Where the pane's shell runs.
    pub fn target(&self) -> &TerminalTarget {
        &self.target
    }

    /// The tab title it opened with.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// Where the pane's shell is.
    pub fn state(&self) -> &PaneState {
        &self.state
    }

    /// The SSH session of the shell (`None` for a local shell).
    pub fn session(&self) -> Option<SessionId> {
        self.link.as_ref().and_then(|link| link.session)
    }

    /// The SSH session's state as last reported on the bus (`None` for local shells).
    pub fn session_state(&self) -> Option<&SessionState> {
        self.session_state.as_ref()
    }

    /// Types `text` into the shell as a paste (bracketed when the shell asked for it).
    pub fn paste(&self, text: &str) {
        let Some(link) = &self.link else {
            return;
        };
        let bytes = lock_model(&link.model).encode_paste(text);
        send(link, bytes);
    }

    fn attach(&mut self, result: moorline_api::KResult<ShellLink>, cx: &mut Context<Self>) {
        match result {
            Ok(link) => {
                self.session_state = link.session.map(|_| SessionState::Connected);
                self._redraw = Some(self.watch_output(&link, cx));
                self.link = Some(link);
                self.state = PaneState::Live;
            }
            Err(error) => self.state = PaneState::Failed(error.to_string()),
        }
        cx.emit(PaneChanged);
        cx.notify();
    }

    fn watch_output(&self, link: &ShellLink, cx: &mut Context<Self>) -> Task<()> {
        let mut changes = link.changes.clone();
        let ended = link.ended.clone();
        cx.spawn(async move |this, cx| {
            while changes.changed().await.is_ok() {
                let finished = *ended.borrow();
                let alive = this.update(cx, |this, cx| {
                    if let Some(status) = finished
                        && this.state == PaneState::Live
                    {
                        this.state = PaneState::Ended(status);
                        cx.emit(PaneChanged);
                    }
                    cx.notify();
                });
                if alive.is_err() || finished.is_some() {
                    break;
                }
            }
        })
    }

    fn on_core_event(&mut self, event: &HubEvent, cx: &mut Context<Self>) {
        let HubEvent::Core(CoreEvent::SessionState { session, state, .. }) = event else {
            return;
        };
        if Some(*session) == self.session() {
            self.session_state = Some(state.clone());
            cx.emit(PaneChanged);
            cx.notify();
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if let Some((key, mods)) = terminal_key(&event.keystroke) {
            self.type_key(&key, mods);
            cx.stop_propagation();
        }
    }

    fn type_key(&self, key: &Key, mods: Modifiers) {
        if let Some(link) = &self.link {
            let bytes = lock_model(&link.model).encode_key(key, mods);
            send(link, bytes);
        }
    }

    fn style(&self, cx: &App) -> TermStyle {
        let theme = cx.theme();
        let mut terminal_font = font(theme.mono_font_family.clone());
        terminal_font.fallbacks = None;
        TermStyle {
            font: terminal_font,
            foreground: theme.foreground,
            background: theme.background,
            cursor: theme.primary,
        }
    }

    fn render_screen(&self, cx: &App) -> Vec<gpui::AnyElement> {
        let Some(link) = &self.link else {
            return Vec::new();
        };
        let (lines, cursor) = {
            let model = lock_model(&link.model);
            (model.visible_lines(), model.cursor())
        };
        let style = self.style(cx);
        let line_height = cx.theme().mono_font_size * LINE_HEIGHT;
        let focused_live = self.state == PaneState::Live;
        lines
            .iter()
            .map(|line| {
                let cursor_col = (focused_live && line.row == cursor.row).then_some(cursor.col);
                let (text, runs) = line_runs(line, &style, cursor_col);
                div()
                    .h(line_height)
                    .whitespace_nowrap()
                    .child(StyledText::new(text).with_runs(runs))
                    .into_any_element()
            })
            .collect()
    }

    fn status_line(&self) -> Option<String> {
        match &self.state {
            PaneState::Opening => Some(t!("terminal.opening").into_owned()),
            PaneState::Live => None,
            PaneState::Ended(Some(code)) => {
                Some(t!("terminal.ended_with", code = code).into_owned())
            }
            PaneState::Ended(None) => Some(t!("terminal.ended").into_owned()),
            PaneState::Failed(error) => Some(t!("terminal.failed", error = error).into_owned()),
        }
    }
}

fn send(link: &ShellLink, bytes: Vec<u8>) {
    if bytes.is_empty() {
        return;
    }
    if link.input.try_send(ShellInput::Data(bytes.into())).is_err() {
        tracing::debug!("terminal input dropped: the shell is busy or gone");
    }
}

impl Render for TerminalPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let status = self.status_line();
        v_flex()
            .id("terminal-pane")
            .key_context(TERMINAL_CONTEXT)
            .track_focus(&self.focus)
            .size_full()
            .p_2()
            .overflow_hidden()
            .bg(theme.background)
            .text_color(theme.foreground)
            .font_family(theme.mono_font_family.clone())
            .text_size(theme.mono_font_size)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_action(cx.listener(|this, _: &SendTab, _, _| {
                this.type_key(&Key::Tab, Modifiers::default());
            }))
            .on_action(cx.listener(|this, _: &SendBackTab, _, _| {
                let shift = Modifiers {
                    shift: true,
                    ..Modifiers::default()
                };
                this.type_key(&Key::Tab, shift);
            }))
            .on_click(cx.listener(|this, _, window, cx| {
                window.focus(&this.focus, cx);
            }))
            .children(self.render_screen(cx))
            .when_some(status, |pane, status| {
                pane.child(
                    div()
                        .pt_2()
                        .text_color(theme.muted_foreground)
                        .child(status),
                )
            })
            .min_h(px(0.))
    }
}

/// Tab and Shift+Tab go to the shell inside a terminal pane.
pub fn bind_terminal_keys(cx: &mut App) {
    cx.bind_keys([
        gpui::KeyBinding::new("tab", SendTab, Some(TERMINAL_CONTEXT)),
        gpui::KeyBinding::new("shift-tab", SendBackTab, Some(TERMINAL_CONTEXT)),
    ]);
}
