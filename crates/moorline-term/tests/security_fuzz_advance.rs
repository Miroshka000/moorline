//! The `advance` fuzz body (`fuzz/src/advance.rs`) on stable Rust: every seed on several screen
//! sizes and chunk lengths, and every pair of seeds one after the other. The nightly CI job runs
//! the same body under libFuzzer (`docs/security/fuzzing.md`).

#[path = "../fuzz/src/advance.rs"]
mod advance;

/// Screen sizes from 1×1 to 125×29, and chunk lengths from one byte to a whole seed.
const SHAPES: [u8; 3] = [0x00, 0x45, 0xff];
const CUTS: [u8; 4] = [0, 2, 16, 127];
/// A `seed` byte that puts no seed in front of the rest.
const NO_SEED: u8 = u8::MAX;

fn seed_byte(index: usize) -> u8 {
    u8::try_from(index).expect("fewer than 255 seeds")
}

#[test]
fn every_seed_goes_through_the_model_in_any_chunks() {
    for seed in 0..advance::SEEDS.len() {
        for shape in SHAPES {
            for cut in CUTS {
                advance::run(&[seed_byte(seed), shape, cut]);
            }
        }
    }
}

#[test]
fn every_pair_of_seeds_goes_through_the_model() {
    for first in 0..advance::SEEDS.len() {
        for second in advance::SEEDS {
            let mut input = vec![seed_byte(first), 0x45, 5];
            input.extend_from_slice(second);
            advance::run(&input);
        }
    }
}

#[test]
fn input_without_a_seed_is_taken_as_is() {
    advance::run(&[]);
    advance::run(&[NO_SEED]);
    advance::run(&[NO_SEED, 0, 0, 0x1b]);
    advance::run(&[NO_SEED, 0xff, 0x7f, 0x1b, b'[', b'6', b'n']);
}
