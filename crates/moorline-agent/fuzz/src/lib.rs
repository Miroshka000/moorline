//! Bodies of the moorline-agent fuzz targets. Each body is also compiled into a stable test of
//! moorline-agent (`tests/security_fuzz_requests.rs`), so `cargo test` runs it on its templates,
//! and the nightly CI job runs it under libFuzzer.

pub mod tool_requests;
