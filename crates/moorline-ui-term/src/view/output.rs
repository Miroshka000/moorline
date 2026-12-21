//! What the remote's output asks of the view: title, directory, bell, clipboard writes,
//! notifications, full-screen apps.

use super::prompt::REMOTE_PROMPT_ARM_DELAY;
use super::{Prompt, TerminalEvent, TerminalView};
use crate::cwd::parse_working_directory;
use crate::display_text::clean_title;
use crate::search::Viewport;
use gpui::{ClipboardItem, Context, SharedString, SystemNotification, Window};
use moorline_api::term::TermEvent;
use std::time::Instant;

/// Largest OSC 52 clipboard write the view offers to keep (bytes).
const MAX_CLIPBOARD_BYTES: usize = 1 << 20;

impl TerminalView {
    /// Handles the model's events after a batch of output and schedules a redraw.
    pub(super) fn after_output(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (events, alt_screen, command_line) = {
            let mut model = self.model.lock();
            let alt_screen = model.is_alt_screen();
            // The line Enter was pressed on, once its echo arrived.
            let command_line = self
                .tui
                .command_line()
                .filter(|_| !alt_screen)
                .map(|abs_line| {
                    let row = Viewport::of(model.as_ref()).row_of(abs_line);
                    model.text_in_rows(row, row)
                });
            (model.take_events(), alt_screen, command_line)
        };
        if let Some(line) = command_line {
            self.tui.prompt_line_updated(&line);
        }
        let mut tui_changed = false;
        let mut bell = false;
        for event in events {
            match event {
                // A flood of BEL is one bell per batch.
                TermEvent::Bell => bell = true,
                event => tui_changed |= self.handle_term_event(event, window, cx),
            }
        }
        if bell {
            cx.emit(TerminalEvent::Bell);
        }
        tui_changed |= self.tui.set_alt_screen(alt_screen);
        if tui_changed {
            self.tui.refresh(self.core.tui_profiles.as_ref());
        }
        self.search_output_changed(cx);
        cx.notify();
    }

    /// One event of the model; true when it may change the TUI buttons.
    fn handle_term_event(
        &mut self,
        event: TermEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match event {
            TermEvent::Bell => cx.emit(TerminalEvent::Bell),
            TermEvent::Title(title) => {
                let title = clean_title(&title);
                self.tui.set_title(&title);
                if title != self.title {
                    self.title.clone_from(&title);
                    cx.emit(TerminalEvent::TitleChanged(title));
                }
                return true;
            }
            TermEvent::WorkingDirectory(report) => self.working_directory_reported(&report, cx),
            TermEvent::ClipboardWrite(text) => self.clipboard_requested(text, window, cx),
            TermEvent::AltScreen(_) => return true,
            TermEvent::CommandStarted { command } => {
                self.tui.command_started(command);
                return true;
            }
            TermEvent::CommandFinished { exit_code } => {
                cx.emit(TerminalEvent::CommandFinished { exit_code });
            }
            TermEvent::Notify { title, body } => self.notify_user(&title, &body, window, cx),
        }
        false
    }

    fn working_directory_reported(&mut self, report: &str, cx: &mut Context<Self>) {
        let Some(cwd) = parse_working_directory(report) else {
            return;
        };
        if self.cwd.as_deref() != Some(cwd.as_str()) {
            self.cwd = Some(cwd.clone());
            cx.emit(TerminalEvent::WorkingDirectoryChanged(cwd));
        }
    }

    /// OSC 52: the clipboard changes only after the user allows it (or allowed this tab).
    fn clipboard_requested(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        if text.len() > MAX_CLIPBOARD_BYTES {
            tracing::debug!(
                bytes = text.len(),
                "clipboard write from the remote is too large"
            );
            return;
        }
        if self.clipboard_allowed {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            return;
        }
        // The remote never pushes aside or rewrites an open question, its own included: the
        // text the user allows is the text they read.
        if self.prompt.is_some() {
            tracing::debug!("clipboard write from the remote ignored while a question is open");
            return;
        }
        let armed_at = cx.background_executor().now() + REMOTE_PROMPT_ARM_DELAY;
        let timers = self.remote_prompt_timers(window, cx);
        let prompt = Prompt::Clipboard {
            text,
            armed_at,
            _timers: timers,
        };
        self.show_prompt(prompt, false, window, cx);
    }

    /// OSC 9 / 777, at most one per interval; a system notification while the window is not
    /// active, an event for the app always.
    fn notify_user(
        &mut self,
        title: &str,
        body: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(notification) = self.notifications.admit(title, body, Instant::now()) else {
            return;
        };
        if !window.is_window_active() {
            let headline = if notification.title.is_empty() {
                self.label.to_string()
            } else {
                format!("{}: {}", self.label, notification.title)
            };
            cx.show_system_notification(SystemNotification {
                tag: SharedString::from(format!("moorline-terminal-{}", cx.entity_id())),
                title: headline.into(),
                body: notification.body.clone().into(),
                actions: Vec::new(),
            });
        }
        cx.emit(TerminalEvent::Notified {
            title: notification.title,
            body: notification.body,
        });
    }
}
