//! What a finished command left: capped stdout and stderr, exit code or signal.

use crate::channels::Incoming;
use russh::{ChannelMsg, Sig};

/// SSH carries the exit status as `u32`; read the bits as `i32` so that Windows NTSTATUS codes
/// (`0xC0000005`) come out as the negative numbers Windows tools show.
pub(crate) fn exit_code(status: u32) -> i32 {
    i32::from_ne_bytes(status.to_ne_bytes())
}

/// `TERM`, `KILL`…, as the server names the signal.
pub(crate) fn signal_name(signal: &Sig) -> String {
    match signal {
        Sig::Custom(name) => name.clone(),
        other => format!("{other:?}"),
    }
}

/// Up to `cap` bytes of a stream; the rest is counted as cut.
pub(crate) struct Capped {
    bytes: Vec<u8>,
    cap: usize,
    cut: bool,
}

impl Capped {
    pub(crate) fn new(cap: usize) -> Self {
        Self {
            bytes: Vec::new(),
            cap,
            cut: false,
        }
    }

    pub(crate) fn push(&mut self, data: &[u8]) {
        let room = self.cap.saturating_sub(self.bytes.len());
        if data.len() > room {
            self.cut = true;
        }
        self.bytes.extend_from_slice(&data[..data.len().min(room)]);
    }

    /// The text, at most `cap` bytes even after invalid UTF-8 became `U+FFFD`, and whether
    /// anything was dropped.
    pub(crate) fn finish(self) -> (String, bool) {
        let mut text = String::from_utf8_lossy(&self.bytes).into_owned();
        let mut cut = self.cut;
        if text.len() > self.cap {
            let mut end = self.cap;
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            text.truncate(end);
            cut = true;
        }
        (text, cut)
    }
}

/// Everything a command sent until its channel closed.
pub(crate) struct Finished {
    pub stdout: Capped,
    pub stderr: Capped,
    pub exit_code: Option<i32>,
    pub signal: Option<String>,
}

impl Finished {
    fn take(&mut self, message: ChannelMsg) {
        match message {
            ChannelMsg::Data { data } => self.stdout.push(&data),
            ChannelMsg::ExtendedData { data, ext: 1 } => self.stderr.push(&data),
            ChannelMsg::ExitStatus { exit_status } => self.exit_code = Some(exit_code(exit_status)),
            ChannelMsg::ExitSignal {
                signal_name: signal,
                ..
            } => {
                self.signal = Some(signal_name(&signal));
            }
            _ => {}
        }
    }
}

/// Reads `channel` until it closes, starting with the `early` messages.
pub(crate) async fn collect(
    channel: &mut impl Incoming,
    early: Vec<ChannelMsg>,
    cap: usize,
) -> Finished {
    let mut finished = Finished {
        stdout: Capped::new(cap),
        stderr: Capped::new(cap),
        exit_code: None,
        signal: None,
    };
    for message in early {
        finished.take(message);
    }
    while let Some(message) = channel.next().await {
        if matches!(message, ChannelMsg::Close) {
            break;
        }
        finished.take(message);
    }
    finished
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_codes_keep_their_bits() {
        assert_eq!(exit_code(3), 3);
        assert_eq!(exit_code(0xC000_0005), -1_073_741_819);
        assert_eq!(signal_name(&Sig::TERM), "TERM");
        assert_eq!(signal_name(&Sig::Custom("WINCH".into())), "WINCH");
    }

    #[test]
    fn caps_hold_even_when_a_character_is_split() {
        let mut capped = Capped::new(4);
        capped.push("aaé".as_bytes());
        capped.push(b"zz");
        let (text, cut) = capped.finish();
        assert!(cut);
        assert_eq!(text, "aaé");
        let mut split = Capped::new(3);
        split.push("aaé".as_bytes());
        let (text, cut) = split.finish();
        assert!(cut && text.len() <= 3, "{text:?}");
        let mut whole = Capped::new(10);
        whole.push(b"ok");
        assert_eq!(whole.finish(), ("ok".to_owned(), false));
    }
}
