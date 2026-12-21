//! `service_status`, `service_action` and `logs`: systemd through `systemctl show` and
//! `journalctl`, log files through SFTP with grep and tail done here.

mod file_tail;
mod logs;
mod since;
mod unit_parse;
mod units;

pub use since::*;

#[cfg(test)]
pub(crate) use unit_parse::UNIT_PROPERTIES;
