//! Bodies of the moorline-term fuzz targets. Each body is also compiled into a stable test of
//! moorline-term (`tests/security_fuzz_advance.rs`), so `cargo test` runs it on a seed corpus and
//! on pseudo-random input, and the nightly CI job runs it under libFuzzer.

pub mod advance;
