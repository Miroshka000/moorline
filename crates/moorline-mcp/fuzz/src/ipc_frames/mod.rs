//! Fuzz body of the bridge protocol: bytes anyone who reaches the app's agent socket can send.
//!
//! Every line goes through the frame types of both directions: what parses must serialize back
//! to one line that parses the same. Then the whole input goes to a real `IpcServer` (its socket
//! or pipe, handshake, call table and cancels) that serves the testkit's `FakeAgentService`. The
//! server must answer only with frames a bridge can read, and without the right token with
//! nothing but `HelloErr`.
//!
//! Input: `[mode, rest…]`. `mode >> 1` below `SEEDS.len()` puts that seed in front of `rest`; an
//! odd `mode` sends a valid `Hello` first, so the fuzzer reaches what an authenticated bridge can.

mod frames;
mod harness;
mod seeds;
mod transport;

pub use seeds::*;

/// Sends the bytes in `data` to the app's server and checks what comes back.
pub fn run(data: &[u8]) {
    let _ = conversation(data);
}

/// [`run`], returning what the server wrote (the stable test looks at it).
pub fn conversation(data: &[u8]) -> Vec<u8> {
    let [mode, rest @ ..] = data else {
        return Vec::new();
    };
    let mut wire = SEEDS
        .get(usize::from(mode >> 1))
        .map_or_else(Vec::new, |seed| seed.to_vec());
    wire.extend_from_slice(rest);
    frames::parse_lines(&wire);
    harness::with_harness(|harness| harness.converse(mode & 1 == 1, &wire))
}
