//! Callbacks wezterm makes while it applies output (bell, titles, OSC 7, notifications, OSC 52),
//! queued until the model turns them into `TermEvent`s.

use crate::sync::lock;
use std::mem::discriminant;
use std::sync::{Arc, Mutex};
use wezterm_term::{Alert, AlertHandler, Clipboard, ClipboardSelection};

/// Most signals kept from one batch of output; the rest is dropped (a stream of
/// notifications must not grow memory).
const MAX_PENDING: usize = 1024;

#[derive(Debug)]
pub(super) enum Signal {
    Alert(Alert),
    /// OSC 52 write to the clipboard (never the primary selection).
    Clipboard(String),
}

/// Shared with wezterm as its alert handler and clipboard.
#[derive(Clone, Default)]
pub(super) struct Signals(Arc<Mutex<Vec<Signal>>>);

impl Signals {
    pub(super) fn drain(&self) -> Vec<Signal> {
        std::mem::take(&mut *lock(&self.0))
    }

    fn push(&self, signal: Signal) {
        let mut pending = lock(&self.0);
        match &signal {
            // Nothing in the API carries these.
            Signal::Alert(
                Alert::TabTitleChanged(_)
                | Alert::SetUserVar { .. }
                | Alert::OutputSinceFocusLost
                | Alert::Progress(_),
            ) => return,
            Signal::Alert(Alert::Bell) if pending.iter().any(|old| same_kind(old, &signal)) => {
                return;
            }
            // State: only the latest value matters, so a storm of titles cannot push it out.
            Signal::Alert(
                Alert::WindowTitleChanged(_)
                | Alert::IconTitleChanged(_)
                | Alert::CurrentWorkingDirectoryChanged
                | Alert::PaletteChanged,
            )
            | Signal::Clipboard(_) => pending.retain(|old| !same_kind(old, &signal)),
            _ => {}
        }
        if pending.len() < MAX_PENDING {
            pending.push(signal);
        }
    }
}

fn same_kind(a: &Signal, b: &Signal) -> bool {
    match (a, b) {
        (Signal::Alert(a), Signal::Alert(b)) => discriminant(a) == discriminant(b),
        (Signal::Clipboard(_), Signal::Clipboard(_)) => true,
        _ => false,
    }
}

impl AlertHandler for Signals {
    fn alert(&mut self, alert: Alert) {
        self.push(Signal::Alert(alert));
    }
}

impl Clipboard for Signals {
    fn set_contents(
        &self,
        selection: ClipboardSelection,
        data: Option<String>,
    ) -> anyhow::Result<()> {
        // Clearing needs no question, and the primary selection is an X11 notion the view
        // cannot honour; only a clipboard write reaches the user.
        if let (ClipboardSelection::Clipboard, Some(text)) = (selection, data) {
            self.push(Signal::Clipboard(text));
        }
        Ok(())
    }
}
