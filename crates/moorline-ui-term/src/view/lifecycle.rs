//! The shell's life: start, run and end (reconnects are in `reconnect.rs`).

use super::error_words::start_error;
use super::{ShellState, TerminalSource, TerminalView};
use crate::shell::{OpenedShell, ShellWriter, open_shell, pty_request, pump_output};
use futures::future::select;
use gpui::{Context, Window};
use moorline_api::event::SessionState;
use moorline_api::ssh::ShellHandle;
use moorline_api::{KError, KResult};
use std::future::Future;
use std::time::Duration;
use tokio::runtime::Handle;

/// Turns off what a full-screen app of the previous shell left on, keeping the text on screen:
/// the main screen with its cursor, DECSTR (margins, origin, cursor keys, keypad, charsets,
/// colours), mouse and focus reports, bracketed paste, kitty keyboard flags, a visible default
/// cursor. An app killed with its connection never turns these off itself, and a new shell
/// would get mouse reports typed at its prompt.
const APP_MODES_RESET: &[u8] = b"\x1b[?1049l\x1b[!p\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1005l\
\x1b[?1006l\x1b[?1015l\x1b[?1016l\x1b[?1004l\x1b[?2004l\x1b[<128u\x1b[?25h\x1b[0 q";

/// How long the view waits for the last output after the shell exited.
const OUTPUT_DRAIN_TIMEOUT: Duration = Duration::from_secs(2);

/// Runs a backend call on the tokio runtime the view was created in.
pub(super) async fn run_on<T: Send + 'static>(
    runtime: Option<Handle>,
    future: impl Future<Output = KResult<T>> + Send + 'static,
) -> KResult<T> {
    let runtime =
        runtime.ok_or_else(|| KError::Internal("no tokio runtime for the terminal".to_owned()))?;
    runtime
        .spawn(future)
        .await
        .map_err(|error| KError::Internal(format!("terminal backend task: {error}")))?
}

impl TerminalView {
    /// Starts the shell again, on a terminal with no modes left from the old one; `note` is
    /// shown first.
    pub(super) fn restart_shell(
        &mut self,
        note: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut bytes = APP_MODES_RESET.to_vec();
        bytes.extend_from_slice(note.unwrap_or_default().as_bytes());
        // Mode changes and text make no reply.
        self.model.advance(&bytes);
        self.start_shell(window, cx);
    }

    /// Starts the shell; output of an older shell is dropped.
    pub(super) fn start_shell(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shell.generation += 1;
        let generation = self.shell.generation;
        self.shell.tasks.clear();
        self.shell.writer = None;
        self.shell.saw_reconnect = false;
        self.set_state(ShellState::Starting, cx);
        let size = self.model.lock().size();
        let open = run_on(
            self.runtime.clone(),
            open_shell(
                self.core.clone(),
                self.source.clone(),
                self.shell.lease.clone(),
                pty_request(size),
            ),
        );
        self.shell
            .tasks
            .push(cx.spawn_in(window, async move |this, cx| {
                let result = open.await;
                let update = this.update_in(cx, |this, window, cx| {
                    this.shell_opened(generation, result, window, cx);
                });
                if update.is_err() {
                    tracing::debug!("terminal closed before its shell started");
                }
            }));
    }

    fn shell_opened(
        &mut self,
        generation: u64,
        result: KResult<OpenedShell>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if generation != self.shell.generation {
            return;
        }
        let OpenedShell { handle, lease } = match result {
            Ok(opened) => opened,
            Err(error) => {
                tracing::debug!(%error, "terminal shell did not start");
                self.set_state(
                    ShellState::Failed {
                        message: start_error(&error),
                    },
                    cx,
                );
                return;
            }
        };
        if lease.is_some() {
            self.shell.lease = lease;
        }
        self.run_shell(generation, handle, window, cx);
        self.set_state(ShellState::Running, cx);
    }

    /// Wires a started shell: input queue, output into the model, and its end.
    fn run_shell(
        &mut self,
        generation: u64,
        handle: ShellHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ShellHandle {
            input,
            output,
            exit,
            ..
        } = handle;
        let (writer, forward) = ShellWriter::new(input);
        // The grid may have changed size while the shell was starting.
        writer.resize(self.model.lock().size());
        let feed = pump_output(
            output,
            self.model.clone(),
            writer.clone(),
            self.wake.clone(),
        );
        let pump = cx.background_executor().spawn(feed);
        let forward = cx.background_executor().spawn(forward);
        let ended = cx.spawn_in(window, async move |this, cx| {
            let code = exit.await.unwrap_or(None);
            let drain = cx.background_executor().timer(OUTPUT_DRAIN_TIMEOUT);
            select(pump, drain).await;
            let update = this.update_in(cx, |this, window, cx| {
                this.shell_ended(generation, code, window, cx);
            });
            if update.is_err() {
                tracing::debug!("terminal closed before its shell ended");
            }
        });
        self.shell.tasks = vec![forward, ended];
        self.shell.writer = Some(writer);
    }

    fn shell_ended(
        &mut self,
        generation: u64,
        code: Option<i32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if generation != self.shell.generation {
            return;
        }
        self.shell.writer = None;
        self.after_output(window, cx);
        if code.is_none() && self.shell.saw_reconnect {
            match self.current_session_state() {
                Some(SessionState::Connected) => self.reopen_after_reconnect(window, cx),
                Some(SessionState::Disconnected { .. }) | None => {
                    self.set_state(ShellState::Exited { code }, cx);
                }
                Some(_) => self.set_state(ShellState::Reconnecting, cx),
            }
            return;
        }
        self.set_state(ShellState::Exited { code }, cx);
    }

    /// Fetches the host label for notifications and empty states.
    pub(super) fn load_label(&mut self, cx: &mut Context<Self>) {
        let TerminalSource::Host(host) = self.source else {
            return;
        };
        let hosts = self.core.hosts.clone();
        let fetch = run_on(self.runtime.clone(), async move { hosts.host(host).await });
        cx.spawn(async move |this, cx| match fetch.await {
            Ok(host) => {
                let update = this.update(cx, |this, cx| {
                    this.label = host.label.into();
                    cx.notify();
                });
                if update.is_err() {
                    tracing::debug!("terminal closed before its host label arrived");
                }
            }
            Err(error) => tracing::debug!(%error, "terminal host label unavailable"),
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::APP_MODES_RESET;
    use moorline_api::term::{Key, Modifiers, MouseReporting, TermSize, TerminalModel};
    use moorline_term::WeztermTerminal;

    #[test]
    fn the_reset_undoes_a_full_screen_apps_modes_on_the_real_model() {
        let size = TermSize {
            cols: 40,
            rows: 5,
            cell_width_px: 8,
            cell_height_px: 16,
        };
        let mut model = WeztermTerminal::new(size, 100);
        model.advance(b"$ vim\r\n");
        let fresh = |model: &WeztermTerminal| {
            (
                model.encode_key(&Key::Escape, Modifiers::default()),
                model.encode_key(&Key::Up, Modifiers::default()),
                model.encode_paste("x"),
            )
        };
        let before = fresh(&model);
        model.advance(b"\x1b[?1049h\x1b[?1h\x1b=\x1b[?1002h\x1b[?1006h\x1b[?2004h\x1b[>11u");
        model.advance(b"\x1b[?25l\x1b[2;4r\x1b(0text");
        assert!(model.is_alt_screen());
        assert_ne!(fresh(&model), before);

        model.advance(APP_MODES_RESET);
        assert!(!model.is_alt_screen());
        assert_eq!(model.mouse_reporting(), MouseReporting::Off);
        assert_eq!(fresh(&model), before);
        assert_ne!(
            model.cursor().shape,
            moorline_api::term::CursorShape::Hidden
        );
        assert_eq!(model.text_in_rows(0, 0).trim_end(), "$ vim");
        // The cursor is back under the command, and `q` is no line-drawing character any more.
        model.advance(b"q");
        assert_eq!(model.text_in_rows(1, 1).trim_end(), "q");
    }
}
