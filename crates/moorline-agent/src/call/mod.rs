//! The path of every tool call: a [`CallPlan`] describes it, the [`Gate`] decides it with
//! `agent::evaluate`, asks a human when the policy says so, and writes one audit record.

mod ask;
mod cancel;
mod gate;
mod plan;
mod record;
mod scope;

pub use gate::*;
pub use plan::*;
pub use scope::audited_call;
