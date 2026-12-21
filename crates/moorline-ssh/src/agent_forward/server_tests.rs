//! Signature questions of the forwarded agent: one at a time per host across connections, and
//! no "for N minutes" shortcut on hosts where agents may run commands.

use super::*;
use crate::agent_forward::keyring::KeySource;
use moorline_api::agent::AgentMode;
use moorline_api::interact::{HostKeyDecision, HostKeyQuestion};
use moorline_testkit::FakeCore;
use moorline_testkit::fixtures::{Fixtures, new_host};
use std::sync::atomic::AtomicUsize;
use std::time::Duration;

/// Answers every signature question with "allow for 10 minutes" after a while, counting the
/// questions and how many were open at once.
#[derive(Default)]
struct SlowUser {
    asked: AtomicUsize,
    open: AtomicUsize,
    most_open: AtomicUsize,
}

#[async_trait]
impl Interaction for SlowUser {
    async fn confirm_host_key(&self, _: HostKeyQuestion) -> HostKeyDecision {
        HostKeyDecision::Reject
    }

    async fn prompt(&self, _: PromptQuestion) -> Option<Vec<Secret>> {
        None
    }

    async fn confirm_agent_signature(&self, _: AgentSignQuestion) -> AgentSignDecision {
        self.asked.fetch_add(1, Ordering::SeqCst);
        let open = self.open.fetch_add(1, Ordering::SeqCst) + 1;
        self.most_open.fetch_max(open, Ordering::SeqCst);
        tokio::time::sleep(Duration::from_millis(50)).await;
        self.open.fetch_sub(1, Ordering::SeqCst);
        AgentSignDecision::AllowFor { minutes: 10 }
    }
}

struct Bed {
    user: Arc<SlowUser>,
    grants: Arc<AgentGrants>,
    fake: FakeCore,
    host: HostId,
}

impl Bed {
    async fn new(mode: AgentMode) -> Self {
        let user = Arc::new(SlowUser::default());
        let fake = FakeCore::builder()
            .fixtures(Fixtures::empty())
            .interaction(user.clone())
            .build();
        let mut host = new_host("forwarding", "10.0.0.1");
        host.agent_forwarding = true;
        host.agent_mode = mode;
        fake.hosts.upsert_host(host.clone()).await.unwrap();
        Self {
            user,
            grants: Arc::new(AgentGrants::default()),
            fake,
            host: host.id,
        }
    }

    /// The agent of one more connection to the host.
    fn connection(&self) -> ForwardedAgent {
        let deps = AgentDeps {
            hosts: self.fake.hosts.clone(),
            identities: self.fake.identities.clone(),
            secrets: self.fake.identities.clone(),
            interaction: self.user.clone(),
            system: SystemAgent::Off,
            grants: Arc::clone(&self.grants),
        };
        ForwardedAgent::new(self.host, deps)
    }

    fn asked(&self) -> usize {
        self.user.asked.load(Ordering::SeqCst)
    }
}

fn key() -> OfferedKey {
    OfferedKey {
        blob: b"blob".to_vec(),
        comment: String::new(),
        label: "key".into(),
        fingerprint: "SHA256:key".into(),
        source: KeySource::System,
    }
}

#[tokio::test]
async fn connections_to_one_host_ask_one_question_at_a_time() {
    let bed = Bed::new(AgentMode::Ask).await;
    let (first, second) = (bed.connection(), bed.connection());
    let key = key();
    let (a, b) = tokio::join!(first.confirm(&key, None), second.confirm(&key, None));
    assert!(a && b);
    assert_eq!(bed.asked(), 2);
    assert_eq!(bed.user.most_open.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn timed_grants_skip_the_question_only_where_agents_cannot_run_commands() {
    for (mode, questions) in [(AgentMode::ReadOnly, 1), (AgentMode::AutoEdits, 2)] {
        let bed = Bed::new(mode).await;
        let agent = bed.connection();
        assert!(agent.confirm(&key(), None).await);
        assert!(agent.confirm(&key(), None).await);
        assert_eq!(bed.asked(), questions, "{mode:?}");
    }
}
