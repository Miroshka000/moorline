//! # moorline-ui-panels
//!
//! The gpui panels of Moorline, on any `moorline_api::core::Core` (real or `fake_core()`):
//! [`HostEditor`], [`SftpPanel`] (two [`FilePane`]s and a [`TransferQueue`]), [`ForwardsPanel`],
//! [`DockerPanel`], [`LogsPanel`], [`SnippetsPanel`], [`ImportWizard`], [`KeyManager`] and
//! [`KnownHostsPanel`]. What they share with the app's own views is in [`look`].
//!
//! How the app uses them:
//! 1. Enter the tokio runtime the core runs on, on the UI thread, before creating a panel
//!    (`let _entered = runtime.enter();`): panels hand every core call to that runtime.
//! 2. Call `gpui_component::init(cx)` and [`init`] (the panels' keys) once at startup.
//! 3. Put each window under a `gpui_component::Root` (dropdowns open in its layer).
//! 4. Create a panel with `cx.new(|cx| SftpPanel::new(core.clone(), None, Some(host), window, cx))`
//!    and subscribe to its events ([`HostEditorEvent`], [`SnippetsEvent`], [`ImportEvent`],
//!    [`KeyManagerEvent`]).
//!
//! Texts come from `locales/en.yml` and `locales/ru.yml` (rust-i18n); the app switches the
//! language with `rust_i18n::set_locale`. Colors and sizes come from the gpui-component theme.

rust_i18n::i18n!("locales", fallback = "en");

mod actions;
mod common;
pub mod docker;
mod forwards;
mod host_editor;
mod import;
mod keys;
mod known_hosts;
#[cfg(test)]
mod locale_tests;
mod logs;
pub mod look;
mod sftp;
mod snippets;
mod ssh_command;
#[cfg(test)]
mod test_support;

pub use actions::init;
pub use docker::DockerPanel;
pub use forwards::ForwardsPanel;
pub use host_editor::{HostEditor, HostEditorEvent};
pub use import::{ImportEvent, ImportWizard};
pub use keys::{KeyManager, KeyManagerEvent, SavedPasswords};
pub use known_hosts::KnownHostsPanel;
pub use logs::{LogSource, LogsPanel};
pub use sftp::{
    CopyItem, CopyTarget, DraggedFiles, FilePane, FilePaneEvent, Location, SftpPanel, TransferQueue,
};
pub use snippets::{SnippetsEvent, SnippetsPanel};
pub use ssh_command::ssh_command;
