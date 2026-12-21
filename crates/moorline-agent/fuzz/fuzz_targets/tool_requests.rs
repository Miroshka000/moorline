//! Tool requests a model can send, through the real agent service and its policy (body:
//! `src/tool_requests/mod.rs`).

#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| moorline_agent_fuzz::tool_requests::run(data));
