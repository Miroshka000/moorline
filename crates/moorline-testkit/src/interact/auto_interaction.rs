use crate::conformance::{InteractionAnswer, InteractionHuman};
use crate::sync::locked;
use async_trait::async_trait;
use moorline_api::interact::{
    AgentSignDecision, AgentSignQuestion, HostKeyDecision, HostKeyQuestion, Interaction,
    PromptQuestion,
};
use moorline_api::secret::Secret;
use std::collections::VecDeque;
use std::sync::Mutex;

/// A question [`AutoInteraction`] was asked.
#[derive(Debug, Clone)]
pub enum Asked {
    HostKey(HostKeyQuestion),
    Prompt(PromptQuestion),
    AgentSignature(AgentSignQuestion),
}

/// [`Interaction`] with fixed answers that records every question. Answers queued with
/// [`InteractionHuman::answer_next`] go first, one per question.
pub struct AutoInteraction {
    host_key: HostKeyDecision,
    /// Answers to prompts, one per prompt (the last repeats); `None` = the user cancels.
    answers: Option<Vec<String>>,
    signature: AgentSignDecision,
    asked: Mutex<Vec<Asked>>,
    queued: Mutex<VecDeque<InteractionAnswer>>,
}

impl AutoInteraction {
    /// Trusts and saves host keys, answers prompts with `password`, allows signatures.
    pub fn trusting(password: &str) -> Self {
        Self {
            host_key: HostKeyDecision::TrustAndSave,
            answers: Some(vec![password.to_owned()]),
            signature: AgentSignDecision::Allow,
            asked: Mutex::new(Vec::new()),
            queued: Mutex::new(VecDeque::new()),
        }
    }

    /// Rejects host keys, cancels prompts, denies signatures: what headless mode does.
    pub fn refusing() -> Self {
        Self {
            host_key: HostKeyDecision::Reject,
            answers: None,
            signature: AgentSignDecision::Deny,
            asked: Mutex::new(Vec::new()),
            queued: Mutex::new(VecDeque::new()),
        }
    }

    pub fn with_host_key(mut self, decision: HostKeyDecision) -> Self {
        self.host_key = decision;
        self
    }

    /// `None` makes every prompt a cancel.
    pub fn with_answers(mut self, answers: Option<Vec<String>>) -> Self {
        self.answers = answers;
        self
    }

    pub fn with_signature(mut self, decision: AgentSignDecision) -> Self {
        self.signature = decision;
        self
    }

    /// Every question so far, oldest first.
    pub fn asked(&self) -> Vec<Asked> {
        locked(&self.asked).clone()
    }

    /// Records `question` and takes the answer queued for it, if any.
    fn record(&self, question: Asked) -> Option<InteractionAnswer> {
        locked(&self.asked).push(question);
        locked(&self.queued).pop_front()
    }
}

impl InteractionHuman for AutoInteraction {
    fn answer_next(&self, answer: InteractionAnswer) {
        locked(&self.queued).push_back(answer);
    }
}

#[async_trait]
impl Interaction for AutoInteraction {
    async fn confirm_host_key(&self, q: HostKeyQuestion) -> HostKeyDecision {
        match self.record(Asked::HostKey(q)) {
            Some(InteractionAnswer::HostKey(decision)) => decision,
            Some(_) => HostKeyDecision::Reject,
            None => self.host_key,
        }
    }

    async fn prompt(&self, q: PromptQuestion) -> Option<Vec<Secret>> {
        let count = q.prompts.len();
        match self.record(Asked::Prompt(q)) {
            Some(InteractionAnswer::Prompt(typed)) => {
                return Some(typed.into_iter().map(Secret::new).collect());
            }
            Some(_) => return None,
            None => {}
        }
        let answers = self.answers.as_ref()?;
        let last = answers.last()?;
        Some(
            (0..count)
                .map(|i| Secret::new(answers.get(i).unwrap_or(last).clone()))
                .collect(),
        )
    }

    async fn confirm_agent_signature(&self, q: AgentSignQuestion) -> AgentSignDecision {
        match self.record(Asked::AgentSignature(q)) {
            Some(InteractionAnswer::Signature(decision)) => decision,
            Some(_) => AgentSignDecision::Deny,
            None => self.signature,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::ids::HostId;

    fn prompt(prompts: usize) -> PromptQuestion {
        PromptQuestion {
            host: HostId::new(),
            name: String::new(),
            instructions: String::new(),
            prompts: vec![("Password: ".into(), false); prompts],
            initiator: None,
        }
    }

    #[tokio::test]
    async fn answers_every_prompt_and_records_questions() {
        let auto = AutoInteraction::trusting("pw");
        let answers = auto.prompt(prompt(2)).await.unwrap();
        assert_eq!(answers.len(), 2);
        assert!(answers.iter().all(|a| a.expose() == "pw"));
        assert!(matches!(auto.asked().as_slice(), [Asked::Prompt(_)]));
        assert!(
            AutoInteraction::refusing()
                .prompt(prompt(1))
                .await
                .is_none()
        );
    }
}
