//! Questions authentication asks the user, through `Interaction`, off the connect budget.

use super::AuthContext;
use crate::keys::AskPassphrase;
use async_trait::async_trait;
use moorline_api::interact::PromptQuestion;
use moorline_api::secret::Secret;

pub(super) struct Asker<'a> {
    pub(super) cx: &'a AuthContext<'a>,
}

impl Asker<'_> {
    /// Free-form prompts (keyboard-interactive); `None` = the user cancelled.
    pub(super) async fn prompts(
        &self,
        name: String,
        instructions: String,
        prompts: Vec<(String, bool)>,
    ) -> Option<Vec<Secret>> {
        let question = PromptQuestion {
            host: self.cx.host.id,
            name,
            instructions,
            prompts,
            initiator: self.cx.initiator.clone(),
        };
        self.cx
            .clock
            .human(self.cx.interaction.prompt(question))
            .await
    }

    /// The account password; `None` = the user cancelled.
    pub(super) async fn password(&self) -> Option<Secret> {
        let host = self.cx.host;
        let name = format!("{}@{}", host.username, host.address);
        let prompts = vec![("Password: ".to_owned(), false)];
        first(self.prompts(name, String::new(), prompts).await)
    }
}

#[async_trait]
impl AskPassphrase for Asker<'_> {
    async fn passphrase(&self, label: &str) -> Option<Secret> {
        let name = format!("Key {label}");
        let instructions = "Enter the passphrase of this key.".to_owned();
        let prompts = vec![("Passphrase: ".to_owned(), false)];
        first(self.prompts(name, instructions, prompts).await)
    }
}

fn first(answers: Option<Vec<Secret>>) -> Option<Secret> {
    answers?.into_iter().next()
}
