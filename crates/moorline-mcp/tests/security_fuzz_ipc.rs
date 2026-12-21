//! The IPC fuzz body (`fuzz/src/ipc_frames/`) on stable Rust: every seed with and without a
//! valid `Hello`, then all seeds on one authenticated connection. A panic in any server task fails
//! the test (tokio would only log it). The nightly CI job runs the same body under libFuzzer
//! (`docs/security/fuzzing.md`).

#[path = "../fuzz/src/ipc_frames/mod.rs"]
mod ipc_frames;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// An odd mode whose seed index is past the seeds: a valid `Hello`, then the input as is.
const HELLO_WITHOUT_SEED: u8 = u8::MAX;
/// Mode of the first seed (`list_tools`, then `cancel`) without and with a valid `Hello`.
const LIST_TOOLS: u8 = 0;
const LIST_TOOLS_AFTER_HELLO: u8 = 1;

#[test]
fn the_harness_reaches_the_server_only_with_the_token() {
    let anonymous = ipc_frames::conversation(&[LIST_TOOLS]);
    assert!(
        anonymous.is_empty(),
        "{}",
        String::from_utf8_lossy(&anonymous)
    );
    let signed_in = String::from_utf8(ipc_frames::conversation(&[LIST_TOOLS_AFTER_HELLO]))
        .expect("UTF-8 frames");
    assert!(
        signed_in.starts_with("{\"type\":\"hello_ok\"") && signed_in.contains("\"type\":\"tools\""),
        "{signed_in}"
    );
}

/// A fuzzing run replaces its server every thousand conversations; the next one still answers.
#[test]
fn a_replaced_server_keeps_answering() {
    for _ in 0..1100 {
        // Not `Hello` first: the server closes at once, so these are quick.
        ipc_frames::run(&[LIST_TOOLS]);
    }
    let signed_in = String::from_utf8(ipc_frames::conversation(&[LIST_TOOLS_AFTER_HELLO]))
        .expect("UTF-8 frames");
    assert!(signed_in.contains("\"type\":\"tools\""), "{signed_in}");
}

#[test]
fn every_seed_reaches_the_server_with_and_without_a_token() {
    let panicked = Arc::new(AtomicBool::new(false));
    let seen = Arc::clone(&panicked);
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        seen.store(true, Ordering::SeqCst);
        report(info);
    }));
    for seed in 0..ipc_frames::SEEDS.len() {
        let mode = u8::try_from(seed * 2).expect("fewer than 128 seeds");
        ipc_frames::run(&[mode]);
        ipc_frames::run(&[mode + 1]);
    }
    let mut all = vec![HELLO_WITHOUT_SEED];
    for seed in ipc_frames::SEEDS {
        all.extend_from_slice(seed);
    }
    ipc_frames::run(&all);
    assert!(
        !panicked.load(Ordering::SeqCst),
        "a server task panicked (see the output)"
    );
}
