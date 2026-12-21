//! Docker on a host: containers, images, logs, over SSH `exec`. [`command`] holds the exact
//! command lines the panel sends and [`parse`] reads their output, so fakes and e2e tests can use
//! the same lines.

mod actions;
pub mod command;
mod exec;
mod keyboard;
pub mod parse;
mod render;
mod render_danger;
mod render_logs;
mod render_rows;
#[cfg(test)]
mod tests;
mod view;

pub use view::DockerPanel;
