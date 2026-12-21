//! Server output through `TerminalModel::advance` (body: `src/advance.rs`).

#![no_main]

libfuzzer_sys::fuzz_target!(|data: &[u8]| moorline_term_fuzz::advance::run(data));
