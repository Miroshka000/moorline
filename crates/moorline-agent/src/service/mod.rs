//! [`AgentServiceImpl`] and what it is built from.

mod agent_service;
mod agent_service_impl;
mod deps;
mod remote_call;

pub use agent_service_impl::*;
pub use deps::*;
pub use remote_call::*;

#[cfg(test)]
mod tests;
