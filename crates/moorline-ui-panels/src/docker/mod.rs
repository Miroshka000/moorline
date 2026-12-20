//! Docker on a host: containers, images, logs, over SSH `exec`. [`command`] holds the exact
//! command lines the panel sends and [`parse`] reads their output, so fakes and e2e tests can use
//! the same lines.

pub mod command;
pub mod parse;
mod render;
#[cfg(test)]
mod tests;
mod view;

pub use view::DockerPanel;
