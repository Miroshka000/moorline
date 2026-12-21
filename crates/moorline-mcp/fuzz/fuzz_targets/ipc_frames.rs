//! Bytes on the app's agent socket, before and after `Hello` (body: `src/ipc_frames.rs`).

#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| moorline_mcp_fuzz::ipc_frames::run(data));
