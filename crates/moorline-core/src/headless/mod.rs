//! Headless mode (`--headless-agent`): no window, so nobody can answer a question.

mod refusing_approver;
mod refusing_interaction;

pub use refusing_approver::*;
pub use refusing_interaction::*;

use moorline_api::agent::Approver;
use moorline_api::interact::Interaction;
use std::sync::Arc;

/// The callbacks the backends get. Headless, they refuse everything whatever the config carries,
/// so a wiring mistake in the app can never let an agent's call through unasked.
pub(crate) fn callbacks(
    headless: bool,
    interaction: Arc<dyn Interaction>,
    approver: Arc<dyn Approver>,
) -> (Arc<dyn Interaction>, Arc<dyn Approver>) {
    if headless {
        (Arc::new(RefusingInteraction), Arc::new(RefusingApprover))
    } else {
        (interaction, approver)
    }
}
