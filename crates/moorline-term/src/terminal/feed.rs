//! Applying output: parse it, hand the actions to wezterm in batches, and look before and after
//! the few that matter to us (screen switches, OSC 133). Replies are collected only when some
//! action may have produced one, so plain output never waits for wezterm's writer thread.

use super::command_line::guess_command;
use super::model::WeztermTerminal;
use super::viewport::oldest;
use moorline_api::term::{Outbound, TermEvent};
use termwiz::escape::csi::{Cursor, DecPrivateMode, DecPrivateModeCode, Device, Mode};
use termwiz::escape::osc::FinalTermSemanticPrompt;
use termwiz::escape::{Action, CSI, Esc, EscCode, OperatingSystemCommand};

/// An action we look at around its application.
enum Hook {
    /// May switch between the primary and the alternate screen; `may_enter`: possibly onto the
    /// alternate one (then the command on the prompt line is read first).
    Screen { may_enter: bool },
    /// OSC 133 shell integration.
    Zone(FinalTermSemanticPrompt),
}

impl WeztermTerminal {
    pub(super) fn feed(&mut self, bytes: &[u8]) -> Outbound {
        let mut actions = Vec::new();
        self.parser
            .parse(bytes, |action| action.append_to(&mut actions));
        let mut batch = Vec::new();
        let mut replies_possible = false;
        for action in actions {
            replies_possible |= may_reply(&action);
            match hook(&action) {
                None => batch.push(action),
                Some(hook) => {
                    self.perform(std::mem::take(&mut batch));
                    self.perform_hooked(action, hook);
                }
            }
        }
        self.perform(batch);
        let term = self.term.get_mut();
        if !term.is_alt_screen_active() {
            self.zones.prune(oldest(term.screen()));
        }
        if replies_possible {
            self.replies.collect(term)
        } else {
            self.replies.take_ready()
        }
    }

    fn perform(&mut self, batch: Vec<Action>) {
        if batch.is_empty() {
            return;
        }
        self.term.get_mut().perform_actions(batch);
        self.drain_signals();
    }

    fn perform_hooked(&mut self, action: Action, hook: Hook) {
        match hook {
            Hook::Screen { may_enter } => {
                let term = self.term.get_mut();
                let was_alt = term.is_alt_screen_active();
                let guess = if may_enter && !was_alt {
                    guess_command(term)
                } else {
                    None
                };
                self.perform(vec![action]);
                if self.term.get_mut().is_alt_screen_active() != was_alt {
                    self.screen_switched(!was_alt, guess);
                }
            }
            Hook::Zone(prompt) => {
                self.perform(vec![action]);
                let term = self.term.get_mut();
                if !term.is_alt_screen_active()
                    && let Some(event) = self.zones.on_prompt(&prompt, term)
                {
                    self.events.push(event);
                }
            }
        }
    }

    fn screen_switched(&mut self, alt: bool, guess: Option<String>) {
        self.viewport.follow_output();
        self.selection = None;
        self.damage.invalidate();
        if alt {
            if let Some(event) = self.zones.alt_screen_entered(guess) {
                self.events.push(event);
            }
            self.events.push(TermEvent::AltScreen(true));
        } else {
            self.events.push(TermEvent::AltScreen(false));
            if let Some(event) = self.zones.alt_screen_left() {
                self.events.push(event);
            }
        }
    }
}

fn hook(action: &Action) -> Option<Hook> {
    let leaves = Some(Hook::Screen { may_enter: false });
    match action {
        Action::CSI(CSI::Mode(
            Mode::SetDecPrivateMode(mode) | Mode::RestoreDecPrivateMode(mode),
        )) if is_alt_screen_mode(mode) => Some(Hook::Screen { may_enter: true }),
        Action::CSI(CSI::Mode(Mode::ResetDecPrivateMode(mode))) if is_alt_screen_mode(mode) => {
            leaves
        }
        Action::CSI(CSI::Device(device)) if matches!(**device, Device::SoftReset) => leaves,
        Action::Esc(Esc::Code(EscCode::FullReset)) => leaves,
        Action::OperatingSystemCommand(osc) => match &**osc {
            OperatingSystemCommand::FinalTermSemanticPrompt(prompt) => {
                Some(Hook::Zone(prompt.clone()))
            }
            _ => None,
        },
        _ => None,
    }
}

fn is_alt_screen_mode(mode: &DecPrivateMode) -> bool {
    matches!(
        mode,
        DecPrivateMode::Code(
            DecPrivateModeCode::ClearAndEnableAlternateScreen
                | DecPrivateModeCode::EnableAlternateScreen
                | DecPrivateModeCode::OptEnableAlternateScreen
        )
    )
}

/// Whether wezterm may write a reply for `action`: queries (DA, DSR, CPR, DECRQM, XTVERSION,
/// XTGETTCAP, DECRQSS, colour and window reports) and kitty graphics. Text, controls, SGR,
/// cursor moves and edits never do (the ENQ answerback is empty).
fn may_reply(action: &Action) -> bool {
    match action {
        Action::Print(_)
        | Action::PrintString(_)
        | Action::Control(_)
        | Action::Esc(_)
        | Action::Sixel(_) => false,
        Action::CSI(CSI::Sgr(_) | CSI::Edit(_)) => false,
        Action::CSI(CSI::Cursor(cursor)) => matches!(cursor, Cursor::RequestActivePositionReport),
        _ => true,
    }
}
