//! What a `ForwardSpec` asks for, checked before anything listens.

mod expiry;
mod plan;

pub(crate) use expiry::*;
pub(crate) use plan::*;
