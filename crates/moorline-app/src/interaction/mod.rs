//! Questions the core asks the user (host keys, passwords, forwarded-agent signatures): the
//! [`InteractionBroker`] (the app's `Interaction`) and the dialogs that answer them.

mod broker;
mod fact;
mod host_key_dialog;
mod prompt_dialog;
mod question_desk;
mod question_dialogs;
mod reply_slot;
mod signature_dialog;

pub use broker::*;
pub use fact::*;
pub use host_key_dialog::*;
pub use prompt_dialog::*;
pub use question_desk::*;
pub use question_dialogs::*;
pub use reply_slot::*;
pub use signature_dialog::*;
