//! OSC 133 command zones (shell integration), and the command behind a full-screen app.
//!
//! With shell integration the shell marks the prompt (A), the start of typing (B), the start of
//! output (C) and the end with the exit status (D); the command is what was typed between B
//! and C. Without it, entering the alternate screen is reported as a command start with the
//! command read off the prompt line (and leaving it as its end), so TUI profiles still match.

use super::command_line::{cursor_point, typed_command};
use super::text::Point;
use super::viewport::to_row;
use moorline_api::term::{CommandZone, TermEvent};
use std::collections::VecDeque;
use termwiz::escape::osc::{FinalTermPromptKind, FinalTermSemanticPrompt};
use wezterm_term::{StableRowIndex, Terminal};

/// Most zones remembered (the scrollback drops older ones sooner).
const MAX_ZONES: usize = 4096;

#[derive(Debug, Clone)]
struct Zone {
    prompt_start: StableRowIndex,
    input_start: Option<Point>,
    output_start: Option<StableRowIndex>,
    output_end: Option<StableRowIndex>,
    exit_code: Option<i32>,
    command: Option<String>,
}

impl Zone {
    fn new(prompt_start: StableRowIndex) -> Self {
        Self {
            prompt_start,
            input_start: None,
            output_start: None,
            output_end: None,
            exit_code: None,
            command: None,
        }
    }

    fn running(&self) -> bool {
        self.output_start.is_some() && self.output_end.is_none()
    }
}

#[derive(Debug, Default)]
pub(super) struct Zones {
    zones: VecDeque<Zone>,
    /// A command start was reported for the alternate screen without shell integration.
    synthetic: bool,
}

impl Zones {
    /// After wezterm applied `prompt` on the primary screen (a fresh line is already made).
    pub(super) fn on_prompt(
        &mut self,
        prompt: &FinalTermSemanticPrompt,
        term: &mut Terminal,
    ) -> Option<TermEvent> {
        use FinalTermSemanticPrompt as P;
        let at = cursor_point(term);
        match prompt {
            P::FreshLineAndStartPrompt { .. } | P::StartPrompt(FinalTermPromptKind::Initial) => {
                self.start(at.row);
                None
            }
            P::MarkEndOfCommandWithFreshLine { .. } => {
                let finished = self.finish(at.row, None);
                self.start(at.row);
                finished
            }
            P::MarkEndOfPromptAndStartOfInputUntilNextMarker
            | P::MarkEndOfPromptAndStartOfInputUntilEndOfLine => {
                self.open(at.row).input_start = Some(at);
                None
            }
            P::MarkEndOfInputAndStartOfOutput { .. } => Some(self.output_started(term, at)),
            P::CommandStatus { status, .. } => self.finish(at.row, Some(*status)),
            P::FreshLine | P::StartPrompt(_) => None,
        }
    }

    fn start(&mut self, row: StableRowIndex) {
        // A prompt drawn again before anything ran (Enter on an empty line, a redraw) replaces
        // the zone that got nothing.
        if self
            .zones
            .back()
            .is_some_and(|zone| zone.output_start.is_none())
        {
            self.zones.pop_back();
        }
        self.zones.push_back(Zone::new(row));
        if self.zones.len() > MAX_ZONES {
            self.zones.pop_front();
        }
    }

    /// The zone that has not run anything yet; a shell that skips the prompt marker (or sends
    /// only B, C and D) gets a new one here.
    fn open(&mut self, row: StableRowIndex) -> &mut Zone {
        if self
            .zones
            .back()
            .is_none_or(|zone| zone.output_start.is_some())
        {
            self.zones.push_back(Zone::new(row));
            if self.zones.len() > MAX_ZONES {
                self.zones.pop_front();
            }
        }
        let last = self.zones.len() - 1;
        &mut self.zones[last]
    }

    fn output_started(&mut self, term: &mut Terminal, at: Point) -> TermEvent {
        let zone = self.open(at.row);
        let command = zone
            .input_start
            .and_then(|input| typed_command(term, input, at));
        zone.output_start = Some(at.row);
        zone.command.clone_from(&command);
        TermEvent::CommandStarted { command }
    }

    fn finish(&mut self, row: StableRowIndex, exit_code: Option<i32>) -> Option<TermEvent> {
        let zone = self.zones.back_mut().filter(|zone| zone.running())?;
        zone.output_end = Some(row);
        zone.exit_code = exit_code;
        Some(TermEvent::CommandFinished { exit_code })
    }

    /// Forgets zones whose prompt left the scrollback.
    pub(super) fn prune(&mut self, oldest: StableRowIndex) {
        while self
            .zones
            .front()
            .is_some_and(|zone| zone.prompt_start < oldest)
        {
            self.zones.pop_front();
        }
    }

    pub(super) fn command_zones(&self, top: StableRowIndex) -> Vec<CommandZone> {
        self.zones
            .iter()
            .map(|zone| CommandZone {
                prompt_start: to_row(zone.prompt_start, top),
                output_start: zone.output_start.map(|row| to_row(row, top)),
                output_end: zone.output_end.map(|row| to_row(row, top)),
                exit_code: zone.exit_code,
                command: zone.command.clone(),
            })
            .collect()
    }

    /// The alternate screen came up; `guess` is the command read off the prompt line before.
    /// Nothing new when shell integration already reported that command (the prompt line may
    /// carry more after it, such as a right-hand prompt).
    pub(super) fn alt_screen_entered(&mut self, guess: Option<String>) -> Option<TermEvent> {
        let guess = guess?;
        let running = self.zones.back().filter(|zone| zone.running());
        if running
            .and_then(|zone| zone.command.as_deref())
            .is_some_and(|command| guess.starts_with(command))
        {
            return None;
        }
        self.synthetic = true;
        Some(TermEvent::CommandStarted {
            command: Some(guess),
        })
    }

    pub(super) fn alt_screen_left(&mut self) -> Option<TermEvent> {
        std::mem::take(&mut self.synthetic)
            .then_some(TermEvent::CommandFinished { exit_code: None })
    }
}
