//! Background jobs: long commands keep running after their call returns a `JobId`;
//! `job_status` reads their output by cursor, `job_cancel` kills their remote processes.

mod buffer;
mod pipe;
mod run;
mod state;
mod table;

pub use buffer::*;
pub use pipe::*;
pub use run::*;
pub use state::JobState;
pub use table::*;
