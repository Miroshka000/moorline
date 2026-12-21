use moorline_api::agent::ToolName;
use moorline_api::ipc::{ClientFrame, Outcome, ServerFrame};
use serde::Serialize;
use serde::de::DeserializeOwned;

/// Each line as a frame of either direction and as a call outcome.
pub(super) fn parse_lines(wire: &[u8]) {
    for line in wire.split(|byte| *byte == b'\n') {
        let Ok(text) = std::str::from_utf8(line) else {
            continue;
        };
        if let Ok(frame) = serde_json::from_str::<ClientFrame>(text) {
            round_trips(&frame);
            if let ClientFrame::Request(request) = &frame {
                let _ = request.method.parse::<ToolName>();
            }
        }
        if let Ok(frame) = serde_json::from_str::<ServerFrame>(text) {
            round_trips(&frame);
        }
        if let Ok(outcome) = serde_json::from_str::<Outcome>(text) {
            round_trips(&outcome);
        }
    }
}

/// A parsed frame serializes back to one line that parses to the same JSON.
fn round_trips<T: Serialize + DeserializeOwned>(frame: &T) {
    let line = serde_json::to_string(frame).expect("a parsed frame serializes");
    assert!(!line.contains('\n'), "a frame takes two lines: {line}");
    let again: T = serde_json::from_str(&line).expect("a serialized frame parses");
    let json = |frame: &T| serde_json::to_value(frame).expect("a frame is JSON");
    assert_eq!(
        json(&again),
        json(frame),
        "a frame changes on its way: {line}"
    );
}

/// Only frames a bridge reads; before a valid `Hello`, at most a `HelloErr`. A line cut off by the
/// end of the conversation is left out.
pub(super) fn check_answers(hello_sent: bool, answers: &[u8]) {
    let complete = answers
        .iter()
        .rposition(|byte| *byte == b'\n')
        .map_or(&answers[..0], |end| &answers[..end]);
    let mut authenticated = false;
    let lines = complete.split(|byte| *byte == b'\n');
    for (n, line) in lines.filter(|line| !line.is_empty()).enumerate() {
        let frame: ServerFrame = serde_json::from_slice(line).unwrap_or_else(|error| {
            panic!(
                "the server wrote a frame no bridge reads ({error}): {}",
                String::from_utf8_lossy(line)
            )
        });
        match frame {
            ServerFrame::HelloOk { .. } => {
                assert!(n == 0 && hello_sent, "HelloOk without the token's Hello");
                authenticated = true;
            }
            ServerFrame::HelloErr { .. } => assert_eq!(n, 0, "HelloErr after the handshake"),
            other => assert!(authenticated, "answered without a valid Hello: {other:?}"),
        }
    }
}
