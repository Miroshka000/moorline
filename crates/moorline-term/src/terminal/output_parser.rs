//! Output bytes → wezterm actions, faster than feeding every byte through vtparse.
//!
//! While vtparse is known to be in its ground state, plain text and CR/LF become actions here
//! directly (vtparse would only print and execute them), and a complete CSI goes to vtparse
//! alone, which leaves it in the ground state again. Anything else goes through vtparse until
//! one of its actions proves it is back in the ground state. A text run arrives at wezterm as
//! one `PrintString` instead of a `Print` per character.

use super::csi_cache::CsiCache;
use termwiz::escape::parser::Parser;
use termwiz::escape::{Action, ControlCode, DeviceControlMode};

/// Text runs shorter than this become one `Print` per character: cheaper than allocating a
/// string for `INFO` between two colour changes.
const SHORT_TEXT_BYTES: usize = 8;
/// DCS that turns on termwiz's tmux control mode, in which `Parser::parse` bypasses vtparse:
/// from then on only `parse` may see the stream.
const TMUX_CONTROL_MODE: (u8, &[i64]) = (b'p', &[1000]);

pub(super) struct OutputParser {
    parser: Parser,
    csi_cache: CsiCache,
    /// vtparse is in its ground state.
    ground: bool,
    /// Every byte goes through `Parser::parse` (tmux control mode began).
    whole: bool,
}

impl Default for OutputParser {
    fn default() -> Self {
        Self {
            parser: Parser::new(),
            csi_cache: CsiCache::default(),
            ground: true,
            whole: false,
        }
    }
}

impl OutputParser {
    /// Appends the actions of `bytes` to `out`, in stream order. Every scan is bounded by what
    /// it consumes, so no input makes this worse than linear.
    pub(super) fn parse(&mut self, mut bytes: &[u8], out: &mut Vec<Action>) {
        while !bytes.is_empty() {
            let used = if self.whole {
                self.parser.parse(bytes, |action| action.append_to(out));
                bytes.len()
            } else if self.ground {
                self.parse_in_ground(bytes, out)
            } else {
                self.parse_until_ground(bytes, out)
            };
            bytes = &bytes[used..];
        }
    }

    /// Takes what is cheap to recognise; at anything else returns 0 and hands over to vtparse.
    fn parse_in_ground(&mut self, bytes: &[u8], out: &mut Vec<Action>) -> usize {
        let text = printable_prefix(bytes);
        if !text.is_empty() {
            if text.len() < SHORT_TEXT_BYTES {
                out.extend(text.chars().map(Action::Print));
            } else {
                out.push(Action::PrintString(text.to_owned()));
            }
            return text.len();
        }
        if let Some(len) = complete_csi_len(bytes) {
            let sequence = &bytes[..len];
            if let Some(actions) = self.csi_cache.get(sequence) {
                out.extend_from_slice(actions);
            } else {
                let first = out.len();
                self.parser.parse(sequence, |action| out.push(action));
                self.csi_cache.insert(sequence, &out[first..]);
            }
            return len;
        }
        match bytes[0] {
            b'\r' => out.push(Action::Control(ControlCode::CarriageReturn)),
            b'\n' => out.push(Action::Control(ControlCode::LineFeed)),
            _ => {
                self.ground = false;
                return 0;
            }
        }
        1
    }

    /// Feeds vtparse a run of printable ASCII, or one other byte, and learns from its actions
    /// whether it is back in the ground state. Printable ASCII keeps vtparse in the ground state
    /// once it is there, so an action proving it anywhere in the run holds at the run's end.
    fn parse_until_ground(&mut self, bytes: &[u8], out: &mut Vec<Action>) -> usize {
        let run = bytes
            .iter()
            .take_while(|byte| (0x20..=0x7e).contains(*byte))
            .count();
        let piece = &bytes[..run.max(1)];
        let (mut ground, mut tmux) = (false, false);
        self.parser.parse(piece, |action| {
            ground |= proves_ground(&action);
            tmux |= enters_tmux_control_mode(&action);
            action.append_to(out);
        });
        self.ground = ground;
        self.whole = tmux;
        piece.len()
    }
}

/// vtparse emits these only on its way into the ground state: it prints only there, and CSI
/// and ESC dispatches end in it. (An OSC can end in the escape state, by `ESC \`.)
fn proves_ground(action: &Action) -> bool {
    matches!(action, Action::Print(_) | Action::CSI(_) | Action::Esc(_))
}

fn enters_tmux_control_mode(action: &Action) -> bool {
    let Action::DeviceControl(DeviceControlMode::Enter(enter)) = action else {
        return false;
    };
    (enter.byte, enter.params.as_slice()) == TMUX_CONTROL_MODE
}

/// The longest prefix vtparse would only print: printable ASCII and well-formed UTF-8 above
/// the C1 controls (U+0080..U+009F are controls to vtparse even when UTF-8 encoded). Stops at
/// the first byte that is anything else, including an incomplete sequence at the end.
fn printable_prefix(bytes: &[u8]) -> &str {
    let mut len = 0;
    while let Some(&lead) = bytes.get(len) {
        let size = match lead {
            0x20..=0x7e => 1,
            0xc2..=0xdf => 2,
            0xe0..=0xef => 3,
            0xf0..=0xf4 => 4,
            _ => break,
        };
        match bytes.get(len..len + size) {
            Some(sequence) if size == 1 || well_formed(sequence) => len += size,
            _ => break,
        }
    }
    // Checked above; a failure would only send the text the slow way.
    std::str::from_utf8(&bytes[..len]).unwrap_or_default()
}

/// A multi-byte sequence as in Unicode table 3-7, minus the C1 controls (C2 80..C2 9F).
fn well_formed(sequence: &[u8]) -> bool {
    let second = match sequence[0] {
        0xc2 | 0xe0 => 0xa0..=0xbf,
        0xed => 0x80..=0x9f,
        0xf0 => 0x90..=0xbf,
        0xf4 => 0x80..=0x8f,
        _ => 0x80..=0xbf,
    };
    second.contains(&sequence[1])
        && sequence[2..]
            .iter()
            .all(|byte| (0x80..=0xbf).contains(byte))
}

/// Length of `ESC [ (0x20..=0x3F)* (0x40..=0x7E)` at the start of `bytes`: from the ground
/// state, every path through vtparse's CSI states on these bytes ends back in it. Controls,
/// DEL and 8-bit bytes inside a CSI are left to vtparse.
fn complete_csi_len(bytes: &[u8]) -> Option<usize> {
    if !bytes.starts_with(b"\x1b[") {
        return None;
    }
    for (at, byte) in bytes.iter().enumerate().skip(2) {
        match byte {
            0x20..=0x3f => {}
            0x40..=0x7e => return Some(at + 1),
            _ => return None,
        }
    }
    None
}

#[cfg(test)]
mod tests;
