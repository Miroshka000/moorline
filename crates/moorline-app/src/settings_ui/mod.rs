//! The settings tab: appearance, transfers, agents and the vault.

mod agent_changes;
mod agents_page;
mod appearance_page;
mod audit_view;
mod choices;
mod commit_field;
mod rule_draft;
mod rule_rows;
mod rule_scope;
mod rules_editor;
mod sensitive_paths;
mod settings_view;
mod token_view;
mod transfers_page;
mod tui_problems;
mod vault_view;

pub use agent_changes::*;
pub use agents_page::*;
pub use appearance_page::*;
pub use audit_view::*;
pub use choices::*;
pub use commit_field::*;
pub use rule_draft::*;
pub use rule_rows::*;
pub use rule_scope::*;
pub use rules_editor::*;
pub use sensitive_paths::*;
pub use settings_view::*;
pub use token_view::*;
pub use transfers_page::*;
pub use tui_problems::*;
pub use vault_view::*;
