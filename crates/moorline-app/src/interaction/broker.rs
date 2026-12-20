use async_trait::async_trait;
use moorline_api::interact::{
    AgentSignDecision, AgentSignQuestion, HostKeyDecision, HostKeyQuestion, Interaction,
    PromptQuestion,
};
use moorline_api::secret::Secret;
use std::sync::Arc;
use tokio::sync::{mpsc, oneshot};

/// A question for the user with the channel its answer goes back on. Dropping the question
/// without answering is the safe answer: reject the key, cancel the prompt, deny the signature.
#[derive(Debug)]
pub enum Question {
    HostKey {
        question: HostKeyQuestion,
        reply: oneshot::Sender<HostKeyDecision>,
    },
    Prompt {
        question: PromptQuestion,
        reply: oneshot::Sender<Option<Vec<Secret>>>,
    },
    AgentSignature {
        question: AgentSignQuestion,
        reply: oneshot::Sender<AgentSignDecision>,
    },
}

impl Question {
    /// The host the question is about.
    pub fn host(&self) -> moorline_api::ids::HostId {
        match self {
            Self::HostKey { question, .. } => question.host,
            Self::Prompt { question, .. } => question.host,
            Self::AgentSignature { question, .. } => question.forwarding_host,
        }
    }
}

/// The app's [`Interaction`]: each question goes to the window, which shows it as a dialog.
pub struct InteractionBroker {
    questions: mpsc::UnboundedSender<Question>,
}

impl InteractionBroker {
    /// The broker and the stream of questions the window answers.
    pub fn new() -> (Arc<Self>, mpsc::UnboundedReceiver<Question>) {
        let (questions, inbox) = mpsc::unbounded_channel();
        (Arc::new(Self { questions }), inbox)
    }

    async fn ask<T>(&self, question: Question, answer: oneshot::Receiver<T>, refusal: T) -> T {
        if self.questions.send(question).is_err() {
            return refusal;
        }
        answer.await.unwrap_or(refusal)
    }
}

#[async_trait]
impl Interaction for InteractionBroker {
    async fn confirm_host_key(&self, question: HostKeyQuestion) -> HostKeyDecision {
        let (reply, answer) = oneshot::channel();
        let question = Question::HostKey { question, reply };
        self.ask(question, answer, HostKeyDecision::Reject).await
    }

    async fn prompt(&self, question: PromptQuestion) -> Option<Vec<Secret>> {
        let (reply, answer) = oneshot::channel();
        let question = Question::Prompt { question, reply };
        self.ask(question, answer, None).await
    }

    async fn confirm_agent_signature(&self, question: AgentSignQuestion) -> AgentSignDecision {
        let (reply, answer) = oneshot::channel();
        let question = Question::AgentSignature { question, reply };
        self.ask(question, answer, AgentSignDecision::Deny).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::ids::HostId;

    fn host_key() -> HostKeyQuestion {
        HostKeyQuestion {
            host: HostId::new(),
            endpoint: "web-1:22".into(),
            key_type: "ssh-ed25519".into(),
            fingerprint: "SHA256:abc".into(),
            changed_from: None,
            initiator: None,
        }
    }

    #[tokio::test]
    async fn answers_come_back_from_the_window() {
        let (broker, mut inbox) = InteractionBroker::new();
        let asking = tokio::spawn(async move { broker.confirm_host_key(host_key()).await });
        match inbox.recv().await {
            Some(Question::HostKey { reply, .. }) => {
                let _sent = reply.send(HostKeyDecision::TrustOnce);
            }
            other => panic!("expected a host key question, got {other:?}"),
        }
        assert_eq!(asking.await.ok(), Some(HostKeyDecision::TrustOnce));
    }

    #[tokio::test]
    async fn a_dismissed_question_is_the_safe_answer() {
        let (broker, mut inbox) = InteractionBroker::new();
        let asking = tokio::spawn({
            let broker = Arc::clone(&broker);
            async move { broker.confirm_host_key(host_key()).await }
        });
        drop(inbox.recv().await);
        assert_eq!(asking.await.ok(), Some(HostKeyDecision::Reject));

        drop(inbox);
        let prompt = PromptQuestion {
            host: HostId::new(),
            name: String::new(),
            instructions: String::new(),
            prompts: vec![("Password: ".into(), false)],
            initiator: None,
        };
        assert!(
            broker.prompt(prompt).await.is_none(),
            "no window, no answer"
        );
    }
}
