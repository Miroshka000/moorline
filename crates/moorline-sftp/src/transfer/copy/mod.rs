//! The data path of one file: a [`Source`] reads chunks (pipelined, over one or several
//! connections), a [`Sink`] writes them. At most `TRANSFER_REQUESTS_IN_FLIGHT` chunks of a file
//! are read and not yet written, and the engine's byte budget caps all files together.
//!
//! Chunks are handed out in offset order, so everything below the [`Frontier`] is written and
//! nothing beyond `frontier + window` is: after a crash, `<name>.moorline-part` can only have
//! holes in its last window. A local sink writes strictly in order and never has holes.

mod dispenser;
mod frontier;
mod open;
mod sink;
mod source;

pub(crate) use frontier::Frontier;
pub(crate) use sink::Sink;
pub(crate) use source::Source;

use super::budget::{MemoryBudget, Reservation};
use super::control::ControlRx;
use super::job::Job;
use dispenser::Dispenser;
use moorline_api::sftp::TRANSFER_REQUESTS_IN_FLIGHT;
use moorline_api::{KError, KResult};
use std::ops::Range;
use std::sync::Arc;
use tokio::sync::{Semaphore, mpsc};

/// Bytes of a file held between reading and writing.
struct Chunk {
    offset: u64,
    data: Vec<u8>,
    reservation: Reservation,
}

/// What a copy needs besides its two ends.
pub(crate) struct CopyEnv<'a> {
    pub(crate) budget: &'a MemoryBudget,
    pub(crate) control: &'a ControlRx,
    pub(crate) frontier: &'a Frontier,
    pub(crate) job: &'a Job,
}

/// Copies `range` of `source` into `sink` in chunks of `chunk` bytes. On success the frontier
/// has reached the end of the range.
pub(crate) async fn copy_range(
    source: &Source,
    sink: &Sink,
    range: Range<u64>,
    chunk: u32,
    env: &CopyEnv<'_>,
) -> KResult<()> {
    let window = Arc::new(Semaphore::new(TRANSFER_REQUESTS_IN_FLIGHT));
    let dispenser = Dispenser::new(range.clone(), chunk);
    let (tx, rx) = mpsc::channel(TRANSFER_REQUESTS_IN_FLIGHT);
    let produce = source.produce(&dispenser, &window, env, tx);
    let consume = sink.consume(rx, env);
    tokio::try_join!(produce, consume)?;
    let reached = env.frontier.contiguous();
    if reached < range.end {
        return Err(KError::Internal(format!(
            "the copy stopped at byte {reached} of {}",
            range.end
        )));
    }
    Ok(())
}
