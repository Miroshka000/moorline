//! Password and keyboard-interactive. A stored password goes first; after it the user is asked.
//! A cancelled question ends the login.

use super::ask::Asker;
use super::attempt::Attempt;
use crate::error::connect_error;
use moorline_api::secret::Secret;
use moorline_api::{KError, KResult};
use russh::MethodKind;
use russh::client::{AuthResult, KeyboardInteractiveAuthResponse, Prompt};

/// Passwords the user may type, like OpenSSH's `NumberOfPasswordPrompts`.
const PASSWORD_PROMPTS: usize = 3;
/// Rounds of keyboard-interactive questions before giving up on a server that keeps asking.
const MAX_ROUNDS: usize = 10;
const KEYBOARD_INTERACTIVE: &str = "keyboard-interactive";

fn cancelled() -> KError {
    KError::AuthFailed("the password prompt was cancelled".into())
}

impl Attempt<'_> {
    /// The stored password of the host's `Password` identity, once.
    pub(super) async fn stored_password_once(&mut self) -> KResult<bool> {
        match self.stored_password.clone() {
            Some(password) => self.send_password(&password).await,
            None => Ok(false),
        }
    }

    /// Asks for the password while the server accepts passwords.
    pub(super) async fn password(&mut self) -> KResult<bool> {
        for _ in 0..PASSWORD_PROMPTS {
            if !self.allows(MethodKind::Password) {
                return Ok(false);
            }
            let asker = Asker { cx: self.cx };
            let password = asker.password().await.ok_or_else(cancelled)?;
            if self.send_password(&password).await? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    async fn send_password(&mut self, password: &Secret) -> KResult<bool> {
        if !self.allows(MethodKind::Password) {
            return Ok(false);
        }
        let result = self
            .handle
            .authenticate_password(self.user(), password.expose())
            .await
            .map_err(connect_error)?;
        Ok(self.record("password", result))
    }

    /// Keyboard-interactive (PAM, one-time codes). A lone hidden prompt is answered with the
    /// stored password once; everything else goes to the user.
    pub(super) async fn keyboard_interactive(&mut self) -> KResult<bool> {
        if !self.allows(MethodKind::KeyboardInteractive) {
            return Ok(false);
        }
        let mut stored = self.stored_password.clone();
        let mut response = self
            .handle
            .authenticate_keyboard_interactive_start(self.user(), None)
            .await
            .map_err(connect_error)?;
        for _ in 0..MAX_ROUNDS {
            let (name, instructions, prompts) = match response {
                KeyboardInteractiveAuthResponse::Success => {
                    return Ok(self.record(KEYBOARD_INTERACTIVE, AuthResult::Success));
                }
                KeyboardInteractiveAuthResponse::Failure {
                    remaining_methods,
                    partial_success,
                } => {
                    let failure = AuthResult::Failure {
                        remaining_methods,
                        partial_success,
                    };
                    return Ok(self.record(KEYBOARD_INTERACTIVE, failure));
                }
                KeyboardInteractiveAuthResponse::InfoRequest {
                    name,
                    instructions,
                    prompts,
                } => (name, instructions, prompts),
            };
            let answers = self
                .answers(name, instructions, prompts, &mut stored)
                .await?;
            response = self
                .handle
                .authenticate_keyboard_interactive_respond(answers)
                .await
                .map_err(connect_error)?;
        }
        Ok(false)
    }

    async fn answers(
        &self,
        name: String,
        instructions: String,
        prompts: Vec<Prompt>,
        stored: &mut Option<Secret>,
    ) -> KResult<Vec<String>> {
        let prompts: Vec<(String, bool)> =
            prompts.into_iter().map(|p| (p.prompt, p.echo)).collect();
        let lone_hidden = matches!(&prompts[..], [(_, false)]);
        let answers = if prompts.is_empty() {
            Vec::new()
        } else if lone_hidden && let Some(password) = stored.take() {
            vec![password]
        } else {
            Asker { cx: self.cx }
                .prompts(name, instructions, prompts)
                .await
                .ok_or_else(cancelled)?
        };
        Ok(answers.iter().map(|a| a.expose().to_owned()).collect())
    }
}
