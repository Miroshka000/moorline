//! OSC sequences: title, working directory, hyperlinks, clipboard, notifications, zones.

use super::{FakeTerminal, Zone};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use moorline_api::term::TermEvent;
use std::sync::Arc;

impl FakeTerminal {
    pub(super) fn osc(&mut self, payload: &str) {
        let (code, rest) = payload.split_once(';').unwrap_or((payload, ""));
        match code {
            "0" | "2" => {
                self.title = rest.to_owned();
                self.events.push(TermEvent::Title(rest.to_owned()));
            }
            "7" => self.events.push(TermEvent::WorkingDirectory(cwd_of(rest))),
            "8" => {
                let uri = rest.split_once(';').map_or("", |(_, uri)| uri);
                self.pen.hyperlink = (!uri.is_empty()).then(|| Arc::from(uri));
            }
            "52" => self.clipboard(rest),
            // `9;4;…` is a progress report, not a notification.
            "9" if !rest.starts_with("4;") => self.notify("", rest),
            "777" => {
                let mut parts = rest.splitn(3, ';').skip(1);
                let title = parts.next().unwrap_or("").to_owned();
                self.notify(&title, parts.next().unwrap_or(""));
            }
            "133" => self.semantic_zone(rest),
            _ => {}
        }
    }

    fn clipboard(&mut self, rest: &str) {
        let data = rest.split_once(';').map_or(rest, |(_, data)| data);
        if let Ok(bytes) = STANDARD.decode(data) {
            let text = String::from_utf8_lossy(&bytes).into_owned();
            self.events.push(TermEvent::ClipboardWrite(text));
        }
    }

    fn notify(&mut self, title: &str, body: &str) {
        self.events.push(TermEvent::Notify {
            title: title.to_owned(),
            body: body.to_owned(),
        });
    }

    fn semantic_zone(&mut self, rest: &str) {
        let line = self.lines.len().saturating_sub(1);
        let mut parts = rest.split(';');
        match parts.next() {
            Some("A") => self.zones.push(Zone {
                prompt_start: line,
                output_start: None,
                output_end: None,
                exit_code: None,
            }),
            Some("C") => {
                if let Some(zone) = self.zones.last_mut() {
                    zone.output_start = Some(line);
                }
                self.events
                    .push(TermEvent::CommandStarted { command: None });
            }
            Some("D") => {
                let exit_code = parts.next().and_then(|code| code.parse().ok());
                if let Some(zone) = self.zones.last_mut() {
                    zone.output_end = Some(line);
                    zone.exit_code = exit_code;
                }
                self.events.push(TermEvent::CommandFinished { exit_code });
            }
            _ => {}
        }
    }
}

/// `file://host/path` → `/path`; anything else as is.
fn cwd_of(uri: &str) -> String {
    match uri.strip_prefix("file://") {
        Some(rest) => rest
            .find('/')
            .map_or(rest, |slash| &rest[slash..])
            .to_owned(),
        None => uri.to_owned(),
    }
}
