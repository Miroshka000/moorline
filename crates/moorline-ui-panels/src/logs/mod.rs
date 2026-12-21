//! The logs panel of a host: the tail of a systemd unit's journal or of a log file.

mod log_source;
mod read;
mod render;
mod view;

#[cfg(test)]
mod tests;

pub use log_source::LogSource;
pub use view::LogsPanel;
