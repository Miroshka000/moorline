//! moorline-core: builds the [`moorline_api::core::Core`] from the real backends. The only crate
//! that names backend types; only `moorline-app` depends on it.
//!
//! [`open()`] (or [`open_with()`] and non-default [`CoreOptions`]):
//! - creates the one event bus (`EVENT_BUS_CAPACITY`) and hands it to every backend;
//! - opens `<data_dir>/vault.sqlite` and unlocks it with the key the user let this device
//!   remember (the OS keyring), the only way in for `--headless-agent`;
//! - reads `<config_dir>/settings.toml` and the user's TUI profiles (`<config_dir>/profiles/`);
//! - builds SSH, SFTP, transfers, forwards, terminals, local shells and the agent service from
//!   their `XDeps`; `SecretSource` goes to `moorline-ssh` and, from [`open_for_window()`], to the
//!   window that shows a saved password to the user; never into the `Core`;
//! - in headless mode refuses every question, whatever callbacks the config carries.
//!
//! Call it inside a tokio runtime and keep that runtime for as long as the `Core` lives: the
//! backends spawn their tasks on it (see the doc of `Core`).

mod headless;
mod open;
mod options;
mod profiles;
mod remote;
mod vault;

pub use headless::{RefusingApprover, RefusingInteraction};
pub use open::{WindowCore, open, open_for_window, open_with};
pub use options::*;
