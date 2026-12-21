//! An "always" grant saved while the user edits the rules in the app: both changes survive.

use super::rig::Rig;
use async_trait::async_trait;
use moorline_api::KResult;
use moorline_api::agent::{
    AgentSettings, ApprovalDecision, PermissionRule, RuleAction, RuleScope, ToolName,
};
use moorline_api::forward::ForwardSpec;
use moorline_api::ids::{ForwardId, GroupId, HostId, SnippetId};
use moorline_api::model::{Group, Host, Snippet};
use moorline_api::store::{AgentSettingsChange, HostStore};
use moorline_testkit::{ApprovalStep, ScriptedApprover};
use serde_json::json;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// The user's edit in the app, saved atomically, as the app does.
fn users_edit(settings: &mut AgentSettings) {
    let deny = PermissionRule::parse("exec(rm *)", RuleAction::Deny, RuleScope::All);
    settings.rules.push(deny.expect("a valid rule"));
}

/// The real store, except that the user saves an edit right before the agent's first write
/// lands: what a race between the two processes looks like at its worst.
struct EditedMeanwhile {
    inner: Arc<dyn HostStore>,
    edited: AtomicBool,
}

impl EditedMeanwhile {
    async fn user_edits_first(&self) -> KResult<()> {
        if !self.edited.swap(true, Ordering::SeqCst) {
            self.inner
                .update_agent_settings(Box::new(users_edit))
                .await?;
        }
        Ok(())
    }
}

#[async_trait]
impl HostStore for EditedMeanwhile {
    async fn hosts(&self) -> KResult<Vec<Host>> {
        self.inner.hosts().await
    }
    async fn host(&self, id: HostId) -> KResult<Host> {
        self.inner.host(id).await
    }
    async fn upsert_host(&self, host: Host) -> KResult<()> {
        self.inner.upsert_host(host).await
    }
    async fn delete_host(&self, id: HostId) -> KResult<()> {
        self.inner.delete_host(id).await
    }
    async fn groups(&self) -> KResult<Vec<Group>> {
        self.inner.groups().await
    }
    async fn upsert_group(&self, g: Group) -> KResult<()> {
        self.inner.upsert_group(g).await
    }
    async fn delete_group(&self, id: GroupId) -> KResult<()> {
        self.inner.delete_group(id).await
    }
    async fn snippets(&self) -> KResult<Vec<Snippet>> {
        self.inner.snippets().await
    }
    async fn upsert_snippet(&self, s: Snippet) -> KResult<()> {
        self.inner.upsert_snippet(s).await
    }
    async fn delete_snippet(&self, id: SnippetId) -> KResult<()> {
        self.inner.delete_snippet(id).await
    }
    async fn forwards(&self) -> KResult<Vec<(ForwardId, ForwardSpec)>> {
        self.inner.forwards().await
    }
    async fn upsert_forward(&self, id: ForwardId, spec: ForwardSpec) -> KResult<()> {
        self.inner.upsert_forward(id, spec).await
    }
    async fn delete_forward(&self, id: ForwardId) -> KResult<()> {
        self.inner.delete_forward(id).await
    }
    async fn agent_settings(&self) -> KResult<AgentSettings> {
        self.inner.agent_settings().await
    }
    async fn set_agent_settings(&self, settings: AgentSettings) -> KResult<()> {
        self.user_edits_first().await?;
        self.inner.set_agent_settings(settings).await
    }
    async fn update_agent_settings(&self, change: AgentSettingsChange) -> KResult<AgentSettings> {
        self.user_edits_first().await?;
        self.inner.update_agent_settings(change).await
    }
}

#[tokio::test]
async fn an_always_grant_keeps_a_rule_the_user_saved_meanwhile() {
    let approver = ScriptedApprover::denying();
    approver.push(ApprovalStep::Answer(ApprovalDecision::AllowAlways));
    let rig = Rig::with_hosts(approver, |inner| {
        Arc::new(EditedMeanwhile {
            inner,
            edited: AtomicBool::new(false),
        })
    });
    let params = json!({"host": "web-2", "command": "make build"});
    rig.call("a", ToolName::Exec, params).await.unwrap();

    let rules: Vec<_> = rig.fake.core.hosts.agent_settings().await.unwrap().rules;
    let said: Vec<_> = rules.iter().map(|r| (r.action, r.to_string())).collect();
    assert!(
        said.contains(&(RuleAction::Deny, "exec(rm *)".to_owned())),
        "the user's rule survived: {said:?}"
    );
    assert!(
        said.contains(&(RuleAction::Allow, "exec(make build)".to_owned())),
        "the grant was saved: {said:?}"
    );
}
