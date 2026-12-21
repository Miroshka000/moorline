//! The shell behind a view: starting it, feeding its output into the model, writing to it.

mod opener;
mod pump;
mod shared_model;
mod writer;

pub(crate) use opener::*;
pub(crate) use pump::*;
pub(crate) use shared_model::*;
pub(crate) use writer::*;
