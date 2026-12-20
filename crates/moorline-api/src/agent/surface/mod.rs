//! The agent tool surface: [`ToolName`], the [`AgentService`] trait and [`dispatch`], all
//! generated from the single table in `table.rs`.

#[macro_use]
mod define;
mod call_context;
mod table;
#[cfg(test)]
mod tests;
mod tool_name;

pub use call_context::*;
pub use table::*;
