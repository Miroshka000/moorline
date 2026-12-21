//! `interaction`: the dialogs the core asks through. Rules: the person's answer comes back as
//! given, a prompt with one answer per field; dismissing a question is the safe answer (reject
//! the key, cancel the prompt, deny the signature); a question whose caller gave up does not
//! hold up the next one. With nobody to ask (headless) every question gets the safe answer.

use super::WAIT;
use moorline_api::ids::HostId;
use moorline_api::interact::{
    AgentSignDecision, AgentSignQuestion, HostKeyDecision, HostKeyQuestion, Interaction,
    PromptQuestion,
};
use moorline_api::secret::Secret;
use std::future::Future;

const SUITE: &str = "interaction";

/// What the person does with the next question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InteractionAnswer {
    HostKey(HostKeyDecision),
    /// One answer per prompt field.
    Prompt(Vec<String>),
    Signature(AgentSignDecision),
    /// Closes the dialog without answering.
    Dismiss,
}

/// The person in front of the dialogs: answers questions in the order they are shown.
pub trait InteractionHuman: Send + Sync {
    /// The next question shown gets `answer`.
    fn answer_next(&self, answer: InteractionAnswer);
}

/// Runs the `interaction` suite; `human` is `None` for an implementation nobody looks at.
pub async fn interaction(subject: &dyn Interaction, human: Option<&dyn InteractionHuman>) {
    let Some(human) = human else {
        safe_answers(subject).await;
        return;
    };
    answers(subject, human).await;
    human.answer_next(InteractionAnswer::Dismiss);
    human.answer_next(InteractionAnswer::Dismiss);
    human.answer_next(InteractionAnswer::Dismiss);
    safe_answers(subject).await;
    caller_gave_up(subject, human).await;
}

fn host_key() -> HostKeyQuestion {
    HostKeyQuestion {
        host: HostId::new(),
        endpoint: "conformance.example:22".into(),
        key_type: "ssh-ed25519".into(),
        fingerprint: "SHA256:conformance".into(),
        changed_from: None,
        initiator: None,
    }
}

fn prompt(fields: usize) -> PromptQuestion {
    PromptQuestion {
        host: HostId::new(),
        name: String::new(),
        instructions: String::new(),
        prompts: (0..fields)
            .map(|i| (format!("Field {i}: "), false))
            .collect(),
        initiator: None,
    }
}

fn signature() -> AgentSignQuestion {
    AgentSignQuestion {
        forwarding_host: HostId::new(),
        key_label: "conformance".into(),
        key_fingerprint: "SHA256:conformance".into(),
        destination: None,
        agent_can_exec: false,
    }
}

async fn within<T>(asked: impl Future<Output = T>, what: &str) -> T {
    tokio::time::timeout(WAIT, asked)
        .await
        .unwrap_or_else(|_| panic!("{SUITE}: {what}: no answer within {WAIT:?}"))
}

fn exposed(answers: Option<Vec<Secret>>) -> Option<Vec<String>> {
    answers.map(|all| all.iter().map(|a| a.expose().to_owned()).collect())
}

async fn answers(subject: &dyn Interaction, human: &dyn InteractionHuman) {
    for decision in [
        HostKeyDecision::TrustOnce,
        HostKeyDecision::TrustAndSave,
        HostKeyDecision::Reject,
    ] {
        human.answer_next(InteractionAnswer::HostKey(decision));
        let got = within(subject.confirm_host_key(host_key()), "a host key").await;
        assert_eq!(got, decision, "{SUITE}: the host key answer comes back");
    }
    let typed = vec!["first 'one'".to_owned(), String::new()];
    human.answer_next(InteractionAnswer::Prompt(typed.clone()));
    let got = within(subject.prompt(prompt(2)), "a prompt").await;
    assert_eq!(
        exposed(got),
        Some(typed),
        "{SUITE}: one answer per field, as typed"
    );
    for decision in [
        AgentSignDecision::Allow,
        AgentSignDecision::AllowFor { minutes: 5 },
        AgentSignDecision::Deny,
    ] {
        human.answer_next(InteractionAnswer::Signature(decision));
        let got = within(subject.confirm_agent_signature(signature()), "a signature").await;
        assert_eq!(got, decision, "{SUITE}: the signature answer comes back");
    }
}

/// The next host key, prompt and signature questions get the safe answers.
async fn safe_answers(subject: &dyn Interaction) {
    let key = within(subject.confirm_host_key(host_key()), "a host key").await;
    assert_eq!(
        key,
        HostKeyDecision::Reject,
        "{SUITE}: unanswered host keys are rejected"
    );
    let typed = within(subject.prompt(prompt(1)), "a prompt").await;
    assert!(typed.is_none(), "{SUITE}: unanswered prompts are cancelled");
    let signed = within(subject.confirm_agent_signature(signature()), "a signature").await;
    assert_eq!(
        signed,
        AgentSignDecision::Deny,
        "{SUITE}: unanswered signatures are denied"
    );
}

async fn caller_gave_up(subject: &dyn Interaction, human: &dyn InteractionHuman) {
    // The question is shown, then its caller goes away before anyone answers it.
    human.answer_next(InteractionAnswer::Dismiss);
    let mut asked = subject.confirm_host_key(host_key());
    let _still_open = tokio::time::timeout(std::time::Duration::from_millis(50), &mut asked).await;
    drop(asked);
    human.answer_next(InteractionAnswer::HostKey(HostKeyDecision::TrustOnce));
    let got = within(
        subject.confirm_host_key(host_key()),
        "after a dropped question",
    )
    .await;
    assert_eq!(
        got,
        HostKeyDecision::TrustOnce,
        "{SUITE}: a dropped question does not hold up the next one"
    );
}
