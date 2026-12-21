//! `advance` speed: 50 MB of typical output in `ADVANCE_CHUNK_BYTES` chunks within 2 s.
//! Timing means something only in release, so the test exists only there: a debug build has
//! nothing to run, rather than a test that passes without measuring.
//! The clock is the thread's CPU time, so time the scheduler gave to other processes does not
//! count, and the median of several runs must fit, not the luckiest one (TERM-1).
//! `cargo test -p moorline-term --release --test throughput -- --ignored --nocapture`.
#![cfg(not(debug_assertions))]

use cpu_time::ThreadTime;
use moorline_api::term::{ADVANCE_CHUNK_BYTES, TermSize, TerminalFactory};
use moorline_term::WeztermTerminals;
use std::time::Duration;

const TOTAL_BYTES: usize = 50 * 1000 * 1000;
const BUDGET: Duration = Duration::from_secs(2);
/// The scrollback the app gives every terminal.
const SCROLLBACK_LINES: usize = 100_000;
/// Runs measured; their median counts.
const RUNS: usize = 5;

/// Coloured log lines, `ls --color` rows, Cyrillic and CJK text, plain lines.
fn sample_output(total: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(total + 4096);
    let mut n = 0u64;
    while out.len() < total {
        let line = match n % 10 {
            0..=5 => format!(
                "2026-12-20T18:59:{:02}Z \x1b[32mINFO\x1b[0m request id={n} path=/api/v1/items \
                 status=\x1b[1;33m200\x1b[0m took={}ms\r\n",
                n % 60,
                n % 997
            ),
            6 | 7 => format!(
                "drwxr-xr-x 2 root root 4096 Dec 20 17:40 \x1b[01;34mdir-{n}\x1b[0m  \
                 \x1b[01;36mlink-{n}\x1b[0m  file-{n}.conf\r\n"
            ),
            8 => format!("подключение к узлу 東京-{n} ✓ готово\r\n"),
            _ => format!("plain text line number {n} with some more words to fill it up\r\n"),
        };
        out.extend_from_slice(line.as_bytes());
        n += 1;
    }
    out
}

fn feed_all(output: &[u8]) -> Duration {
    let size = TermSize {
        cols: 200,
        rows: 50,
        cell_width_px: 8,
        cell_height_px: 16,
    };
    let mut terminal = WeztermTerminals::new().create(size, SCROLLBACK_LINES);
    let started = ThreadTime::now();
    for chunk in output.chunks(ADVANCE_CHUNK_BYTES) {
        assert!(terminal.advance(chunk).is_empty());
    }
    let elapsed = started.elapsed();
    assert_eq!(terminal.scrollback_len(), SCROLLBACK_LINES);
    elapsed
}

#[test]
#[ignore = "timing: run with --release -- --ignored"]
fn advance_50_mb_in_chunks_within_two_seconds() {
    let output = sample_output(TOTAL_BYTES);
    let mut runs: Vec<Duration> = (0..RUNS).map(|_| feed_all(&output)).collect();
    runs.sort();
    let median = runs[RUNS / 2];
    let mib_per_s = output.len() as f64 / 1_048_576.0 / median.as_secs_f64();
    eprintln!(
        "advance: {} bytes, CPU time of runs {runs:?}, median {median:?} ({mib_per_s:.1} MiB/s)",
        output.len()
    );
    assert!(
        median < BUDGET,
        "median of {RUNS}: {median:?} for {} bytes",
        output.len()
    );
}
