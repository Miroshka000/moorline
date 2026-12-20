//! Questions the core asks the user (host keys, passwords, forwarded-agent signatures): the
//! [`InteractionBroker`] (the app's `Interaction`) and the dialogs that answer them.

mod broker;
mod question_desk;
mod question_dialogs;

pub use broker::*;
pub use question_desk::*;
pub use question_dialogs::*;
