//! A small VT parser: splits output into printable characters, C0 controls, CSI and OSC
//! sequences, across chunk boundaries. DCS/APC/PM/SOS payloads (Sixel, Kitty graphics) are
//! skipped.

/// Longest CSI parameter string or OSC payload kept; the rest of a longer one is dropped.
const MAX_SEQUENCE_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Action {
    Print(char),
    CarriageReturn,
    LineFeed,
    Backspace,
    Tab,
    Bell,
    /// `ESC [ <params> <final>`; `params` raw, e.g. `?1049` or `38;2;255;0;0`.
    Csi {
        params: String,
        final_byte: char,
    },
    /// `ESC ] <payload> (BEL | ESC \)`.
    Osc(String),
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum State {
    #[default]
    Ground,
    Escape,
    /// `ESC (`, `ESC #` and the like: one more byte to skip.
    EscapeIntermediate,
    Csi,
    Osc,
    OscEscape,
    /// Inside DCS/APC/PM/SOS until ST.
    Ignore,
    IgnoreEscape,
}

#[derive(Debug, Default)]
pub(super) struct Parser {
    state: State,
    sequence: Vec<u8>,
    utf8: Vec<u8>,
}

impl Parser {
    pub(super) fn feed(&mut self, bytes: &[u8], out: &mut Vec<Action>) {
        for &byte in bytes {
            self.byte(byte, out);
        }
    }

    fn byte(&mut self, byte: u8, out: &mut Vec<Action>) {
        match self.state {
            State::Ground => self.ground(byte, out),
            State::Escape => self.escape(byte),
            State::EscapeIntermediate => self.state = State::Ground,
            State::Csi => self.csi(byte, out),
            State::Osc => match byte {
                0x07 => self.finish_osc(out),
                0x1b => self.state = State::OscEscape,
                _ => self.keep(byte),
            },
            State::OscEscape => {
                // `ESC \` ends the OSC; anything else ends it too, like xterm does.
                self.finish_osc(out);
                if byte != b'\\' {
                    self.byte(byte, out);
                }
            }
            State::Ignore => {
                if byte == 0x1b {
                    self.state = State::IgnoreEscape;
                }
            }
            State::IgnoreEscape => {
                self.state = if byte == b'\\' {
                    State::Ground
                } else {
                    State::Ignore
                };
            }
        }
    }

    fn ground(&mut self, byte: u8, out: &mut Vec<Action>) {
        if byte >= 0x80 {
            self.utf8_byte(byte, out);
            return;
        }
        if !self.utf8.is_empty() {
            // A character cut short by an ASCII byte.
            out.push(Action::Print(char::REPLACEMENT_CHARACTER));
            self.utf8.clear();
        }
        let action = match byte {
            0x07 => Action::Bell,
            0x08 => Action::Backspace,
            0x09 => Action::Tab,
            0x0a..=0x0c => Action::LineFeed,
            0x0d => Action::CarriageReturn,
            0x1b => {
                self.state = State::Escape;
                return;
            }
            0x20..=0x7e => Action::Print(char::from(byte)),
            _ => return,
        };
        out.push(action);
    }

    fn utf8_byte(&mut self, byte: u8, out: &mut Vec<Action>) {
        self.utf8.push(byte);
        match std::str::from_utf8(&self.utf8) {
            Ok(text) => {
                out.extend(text.chars().map(Action::Print));
                self.utf8.clear();
            }
            Err(error) if error.error_len().is_some() || self.utf8.len() >= 4 => {
                out.push(Action::Print(char::REPLACEMENT_CHARACTER));
                self.utf8.clear();
            }
            Err(_) => {}
        }
    }

    fn escape(&mut self, byte: u8) {
        self.sequence.clear();
        self.state = match byte {
            b'[' => State::Csi,
            b']' => State::Osc,
            b'P' | b'_' | b'^' | b'X' => State::Ignore,
            0x20..=0x2f => State::EscapeIntermediate,
            _ => State::Ground,
        };
    }

    fn csi(&mut self, byte: u8, out: &mut Vec<Action>) {
        match byte {
            0x40..=0x7e => {
                let params = String::from_utf8_lossy(&self.sequence).into_owned();
                out.push(Action::Csi {
                    params,
                    final_byte: char::from(byte),
                });
                self.state = State::Ground;
            }
            0x1b => self.state = State::Escape,
            _ => self.keep(byte),
        }
    }

    fn finish_osc(&mut self, out: &mut Vec<Action>) {
        out.push(Action::Osc(
            String::from_utf8_lossy(&self.sequence).into_owned(),
        ));
        self.sequence.clear();
        self.state = State::Ground;
    }

    fn keep(&mut self, byte: u8) {
        if self.sequence.len() < MAX_SEQUENCE_BYTES {
            self.sequence.push(byte);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(chunks: &[&[u8]]) -> Vec<Action> {
        let mut parser = Parser::default();
        let mut out = Vec::new();
        for chunk in chunks {
            parser.feed(chunk, &mut out);
        }
        out
    }

    #[test]
    fn splits_text_controls_and_sequences_across_chunks() {
        let actions = parse(&[
            b"a\x1b[3",
            b"1mb\r\n",
            "п".as_bytes(),
            b"\x1b]0;ti",
            b"tle\x07",
        ]);
        assert_eq!(
            actions,
            vec![
                Action::Print('a'),
                Action::Csi {
                    params: "31".into(),
                    final_byte: 'm'
                },
                Action::Print('b'),
                Action::CarriageReturn,
                Action::LineFeed,
                Action::Print('п'),
                Action::Osc("0;title".into()),
            ]
        );
    }

    #[test]
    fn utf8_split_between_chunks_and_skipped_payloads() {
        let bytes = "ж".as_bytes();
        let actions = parse(&[
            &bytes[..1],
            &bytes[1..],
            b"\x1bPq#0;2;0;0;0\x1b\\x\x1b]7;file://h/tmp\x1b\\",
        ]);
        assert_eq!(
            actions,
            vec![
                Action::Print('ж'),
                Action::Print('x'),
                Action::Osc("7;file://h/tmp".into()),
            ]
        );
        assert_eq!(
            parse(&[b"\xff"]),
            vec![Action::Print(char::REPLACEMENT_CHARACTER)]
        );
    }
}
