//! wezterm's callbacks turned into `TermEvent`s: bell, titles, OSC 7, notifications, OSC 52,
//! redefined colours.

use super::model::WeztermTerminal;
use super::signals::Signal;
use moorline_api::term::TermEvent;
use wezterm_term::Alert;

/// Longest title, notification title or body kept; an app can send megabytes in one OSC.
const MAX_TEXT_CHARS: usize = 1024;
/// Longest OSC 7 path passed on; longer ones are not a path the SFTP panel can open.
const MAX_PATH_CHARS: usize = 4096;
/// Largest OSC 52 text passed on to the view; bigger writes are dropped.
const MAX_CLIPBOARD_BYTES: usize = 1 << 20;

/// OSC 1 (icon) wins over OSC 2 (window), as in xterm and wezterm.
#[derive(Debug, Default)]
pub(super) struct Title {
    window: Option<String>,
    icon: Option<String>,
}

impl Title {
    pub(super) fn current(&self) -> String {
        self.icon
            .as_ref()
            .or(self.window.as_ref())
            .cloned()
            .unwrap_or_default()
    }
}

impl WeztermTerminal {
    pub(super) fn drain_signals(&mut self) {
        for signal in self.signals.drain() {
            match signal {
                Signal::Alert(alert) => self.on_alert(alert),
                Signal::Clipboard(text) if text.len() <= MAX_CLIPBOARD_BYTES => {
                    self.events.push(TermEvent::ClipboardWrite(text));
                }
                Signal::Clipboard(text) => {
                    tracing::warn!(bytes = text.len(), "OSC 52 write is too large, dropped");
                }
            }
        }
    }

    fn on_alert(&mut self, alert: Alert) {
        match alert {
            Alert::Bell => self.events.push(TermEvent::Bell),
            Alert::ToastNotification { title, body, .. } => self.events.push(TermEvent::Notify {
                title: truncate(&title.unwrap_or_default(), MAX_TEXT_CHARS),
                body: truncate(&body, MAX_TEXT_CHARS),
            }),
            Alert::CurrentWorkingDirectoryChanged => {
                let url = self.term.get_mut().get_current_dir();
                let path = url.and_then(|url| cwd_path(url.scheme(), url.path()));
                if let Some(path) = path.filter(|path| path.chars().count() <= MAX_PATH_CHARS) {
                    self.events.push(TermEvent::WorkingDirectory(path));
                }
            }
            Alert::WindowTitleChanged(title) => self.set_title(Some(title), false),
            Alert::IconTitleChanged(title) => self.set_title(title, true),
            Alert::PaletteChanged => {
                let term = self.term.get_mut();
                let configured = term.get_config().color_palette();
                if self.palette.refresh(&term.palette(), &configured) {
                    self.damage.invalidate();
                }
            }
            Alert::TabTitleChanged(_)
            | Alert::SetUserVar { .. }
            | Alert::OutputSinceFocusLost
            | Alert::Progress(_) => {}
        }
    }

    fn set_title(&mut self, title: Option<String>, icon: bool) {
        let before = self.title.current();
        let title = title.map(|title| truncate(&title, MAX_TEXT_CHARS));
        if icon {
            self.title.icon = title;
        } else {
            self.title.window = title;
        }
        let now = self.title.current();
        if now != before {
            self.events.push(TermEvent::Title(now));
        }
    }
}

fn truncate(text: &str, chars: usize) -> String {
    text.chars().take(chars).collect()
}

/// The path of an OSC 7 URL (`file://host/path`), decoded; `/C:/x` becomes `C:/x`.
fn cwd_path(scheme: &str, path: &str) -> Option<String> {
    if !matches!(scheme, "file" | "kitty-shell-cwd") || path.is_empty() {
        return None;
    }
    let path = percent_decode(path);
    let bytes = path.as_bytes();
    let drive =
        bytes.len() >= 3 && bytes[0] == b'/' && bytes[1].is_ascii_alphabetic() && bytes[2] == b':';
    Some(if drive { path[1..].to_owned() } else { path })
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let hex = |at: usize| bytes.get(at).and_then(|b| char::from(*b).to_digit(16));
        match (bytes[index], hex(index + 1), hex(index + 2)) {
            (b'%', Some(high), Some(low)) => {
                out.push(u8::try_from(high * 16 + low).unwrap_or(b'?'));
                index += 3;
            }
            (byte, _, _) => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn osc7_paths_are_decoded() {
        assert_eq!(
            cwd_path("file", "/srv/my%20site").as_deref(),
            Some("/srv/my site")
        );
        assert_eq!(
            cwd_path("file", "/C:/Users/me").as_deref(),
            Some("C:/Users/me")
        );
        assert_eq!(cwd_path("http", "/x"), None);
        assert_eq!(percent_decode("%zz%41"), "%zzA");
    }
}
