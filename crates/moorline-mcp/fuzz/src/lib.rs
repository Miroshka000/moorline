//! Bodies of the moorline-mcp fuzz targets. Each body is also compiled into a stable test of
//! moorline-mcp (`tests/security_fuzz_ipc.rs`), so `cargo test` runs it on a seed corpus, and
//! the nightly CI job runs it under libFuzzer.

pub mod ipc_frames;
