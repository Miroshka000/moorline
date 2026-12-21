//! Test content: reproducible pseudo-random bytes and SHA-256 helpers that never hold a big file
//! in memory.

use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::Path;

/// Pseudo-random bytes, the same for the same seed.
pub fn content(len: usize, seed: u64) -> Vec<u8> {
    let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state.to_le_bytes()[0]
        })
        .collect()
}

pub fn sha256(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}

/// Pseudo-random bytes, eight per step: fast enough for files of gigabytes in a debug build.
fn block(len: usize, seed: u64) -> Vec<u8> {
    let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    let mut out = Vec::with_capacity(len + 8);
    while out.len() < len {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        out.extend_from_slice(&state.to_le_bytes());
    }
    out.truncate(len);
    out
}

/// Writes `len` pseudo-random bytes to `path` a megabyte at a time; returns their SHA-256.
pub fn write_big_file(path: &Path, len: u64, seed: u64) -> String {
    const BLOCK: u64 = 1024 * 1024;
    let mut file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let mut hasher = Sha256::new();
    let mut written = 0;
    let mut block_seed = seed;
    while written < len {
        let size = (len - written).min(BLOCK);
        let block = block(size as usize, block_seed);
        block_seed = block_seed.wrapping_add(1);
        hasher.update(&block);
        file.write_all(&block).unwrap();
        written += size;
    }
    file.flush().unwrap();
    hex::encode(hasher.finalize())
}

/// SHA-256 of a local file, streamed.
pub fn sha256_file(path: &Path) -> String {
    let mut file = std::fs::File::open(path).unwrap();
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1024 * 1024];
    loop {
        let read = file.read(&mut buf).unwrap();
        if read == 0 {
            return hex::encode(hasher.finalize());
        }
        hasher.update(&buf[..read]);
    }
}
