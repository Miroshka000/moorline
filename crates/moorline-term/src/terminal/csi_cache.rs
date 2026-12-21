//! Actions of recently seen CSIs. Typical output repeats a handful of colour changes on every
//! line, and parsing each again through vtparse is a fair share of `advance`. A complete CSI
//! read from the ground state always yields the same actions and leaves vtparse as it was.

use termwiz::escape::Action;

/// Slots of the direct-mapped cache.
const SLOTS: usize = 64;
/// Longer sequences are parsed every time: they are rarely repeated.
const MAX_SEQUENCE_BYTES: usize = 32;

#[derive(Default)]
pub(super) struct CsiCache {
    slots: Vec<Option<Entry>>,
}

struct Entry {
    sequence: Box<[u8]>,
    actions: Vec<Action>,
}

impl CsiCache {
    /// The actions cached for `sequence`.
    pub(super) fn get(&self, sequence: &[u8]) -> Option<&[Action]> {
        if sequence.len() > MAX_SEQUENCE_BYTES {
            return None;
        }
        match self.slots.get(slot(sequence))? {
            Some(entry) if *entry.sequence == *sequence => Some(&entry.actions),
            _ => None,
        }
    }

    /// Remembers the actions of `sequence`, replacing whatever shared its slot.
    pub(super) fn insert(&mut self, sequence: &[u8], actions: &[Action]) {
        if sequence.len() > MAX_SEQUENCE_BYTES {
            return;
        }
        if self.slots.is_empty() {
            self.slots.resize_with(SLOTS, || None);
        }
        let index = slot(sequence);
        self.slots[index] = Some(Entry {
            sequence: sequence.into(),
            actions: actions.to_vec(),
        });
    }
}

/// FNV-1a: sequences are a few bytes, and a stronger hash would cost more than the parse saved.
fn slot(sequence: &[u8]) -> usize {
    let hash = sequence
        .iter()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
        });
    usize::try_from(hash % SLOTS as u64).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use termwiz::escape::ControlCode;

    #[test]
    fn a_sequence_is_found_until_another_takes_its_slot() {
        let mut cache = CsiCache::default();
        let bell = [Action::Control(ControlCode::Bell)];
        assert!(cache.get(b"\x1b[0m").is_none());
        cache.insert(b"\x1b[0m", &bell);
        assert_eq!(cache.get(b"\x1b[0m"), Some(&bell[..]));
        assert!(cache.get(b"\x1b[1m").is_none());
        let rival = (0u16..)
            .map(|n| format!("\x1b[{n}m").into_bytes())
            .find(|other| other != b"\x1b[0m" && slot(other) == slot(b"\x1b[0m"))
            .unwrap();
        cache.insert(&rival, &[]);
        assert!(cache.get(b"\x1b[0m").is_none());
        let long = [b"\x1b[".as_slice(), &[b'1'; 40], b"m"].concat();
        cache.insert(&long, &bell);
        assert!(cache.get(&long).is_none());
    }
}
