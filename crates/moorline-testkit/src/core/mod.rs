//! [`fake_core`], [`FakeCore`] and its builder.

mod parts;

use crate::fixtures::Fixtures;
use crate::*;
use moorline_api::agent::Approver;
use moorline_api::core::Core;
use moorline_api::event::{CoreEvent, EVENT_BUS_CAPACITY};
use moorline_api::interact::Interaction;
use parts::Parts;
use std::sync::Arc;
use tokio::sync::broadcast;

/// The whole [`Core`] on fakes with the demo fixtures, the vault unlocked: `hosts.hosts()`
/// answers at once. Interactions trust everything; agent approvals are denied.
pub fn fake_core() -> Core {
    FakeCore::builder().build().core
}

/// How the fake vault starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VaultStart {
    #[default]
    Unlocked,
    /// Locked with [`FAKE_MASTER_PASSWORD`].
    Locked,
    /// No vault yet: the app shows "create a vault"; the fixtures appear after `initialize`.
    Uninitialized,
}

/// Builds a [`FakeCore`]: fixtures, vault state and the human-facing callbacks are pluggable.
pub struct FakeCoreBuilder {
    fixtures: Fixtures,
    vault: VaultStart,
    interaction: Option<Arc<dyn Interaction>>,
    approver: Option<Arc<dyn Approver>>,
    terminals: FakeTerminalFactory,
}

/// A fake core plus handles to the concrete fakes, for scripting and inspection.
pub struct FakeCore {
    pub core: Core,
    pub vault: Arc<FakeVault>,
    pub hosts: Arc<FakeHostStore>,
    /// Also the core's `SecretSource`, which `Core` deliberately leaves out.
    pub identities: Arc<FakeIdentityStore>,
    pub known_hosts: Arc<FakeKnownHosts>,
    pub audit: Arc<FakeAuditLog>,
    pub settings: Arc<FakeSettingsStore>,
    pub sessions: Arc<FakeSessionManager>,
    pub fs_world: FakeFsWorld,
    pub transfers: Arc<FakeTransferEngine>,
    pub forwards: Arc<FakeForwardManager>,
    pub agent: Arc<FakeAgentService>,
    pub exec: ExecTable,
    pub interaction: Arc<dyn Interaction>,
    pub approver: Arc<dyn Approver>,
}

impl FakeCore {
    pub fn builder() -> FakeCoreBuilder {
        FakeCoreBuilder {
            fixtures: Fixtures::demo(),
            vault: VaultStart::Unlocked,
            interaction: None,
            approver: None,
            terminals: FakeTerminalFactory::demo(),
        }
    }
}

impl FakeCoreBuilder {
    pub fn fixtures(mut self, fixtures: Fixtures) -> Self {
        self.fixtures = fixtures;
        self
    }

    pub fn vault(mut self, start: VaultStart) -> Self {
        self.vault = start;
        self
    }

    /// The app's dialogs; default [`AutoInteraction::trusting`].
    pub fn interaction(mut self, interaction: Arc<dyn Interaction>) -> Self {
        self.interaction = Some(interaction);
        self
    }

    /// The app's approval bar; default [`ScriptedApprover::denying`].
    pub fn approver(mut self, approver: Arc<dyn Approver>) -> Self {
        self.approver = Some(approver);
        self
    }

    pub fn terminals(mut self, terminals: FakeTerminalFactory) -> Self {
        self.terminals = terminals;
        self
    }

    /// Builds without touching a runtime; tasks start only when the fakes are used.
    pub fn build(self) -> FakeCore {
        let (events, _) = broadcast::channel::<CoreEvent>(EVENT_BUS_CAPACITY);
        let gate = match self.vault {
            VaultStart::Unlocked => VaultGate::unlocked(FAKE_MASTER_PASSWORD),
            VaultStart::Locked => VaultGate::locked(FAKE_MASTER_PASSWORD),
            VaultStart::Uninitialized => VaultGate::uninitialized(),
        };
        let password = crate::fixtures::ADMIN_PASSWORD_VALUE;
        let interaction = self
            .interaction
            .unwrap_or_else(|| Arc::new(AutoInteraction::trusting(password)));
        let approver = self
            .approver
            .unwrap_or_else(|| Arc::new(ScriptedApprover::denying()));
        let parts = Parts::new(&self.fixtures, gate, events.clone(), interaction, approver);
        parts.seed(&self.fixtures);
        parts.into_fake_core(events, self.terminals)
    }
}
