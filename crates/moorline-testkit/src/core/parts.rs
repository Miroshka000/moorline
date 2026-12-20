//! Wiring the fakes together, like `moorline_core::open` wires the real backends.

use super::FakeCore;
use crate::fixtures::{Fixtures, fixture_time};
use crate::*;
use moorline_api::agent::{Approver, ToolName};
use moorline_api::core::Core;
use moorline_api::event::CoreEvent;
use moorline_api::interact::Interaction;
use moorline_api::model::{AuditOutcome, NewAuditEntry};
use moorline_api::settings::Settings;
use std::sync::Arc;
use tokio::sync::broadcast;

/// The fakes before they are put together.
pub(super) struct Parts {
    vault: Arc<FakeVault>,
    hosts: Arc<FakeHostStore>,
    identities: Arc<FakeIdentityStore>,
    known_hosts: Arc<FakeKnownHosts>,
    audit: Arc<FakeAuditLog>,
    settings: Arc<FakeSettingsStore>,
    sessions: Arc<FakeSessionManager>,
    fs_world: FakeFsWorld,
    fs: Arc<FakeRemoteFsFactory>,
    transfers: Arc<FakeTransferEngine>,
    forwards: Arc<FakeForwardManager>,
    agent: Arc<FakeAgentService>,
    exec: ExecTable,
    interaction: Arc<dyn Interaction>,
    approver: Arc<dyn Approver>,
}

impl Parts {
    pub(super) fn new(
        fixtures: &Fixtures,
        gate: VaultGate,
        events: broadcast::Sender<CoreEvent>,
        interaction: Arc<dyn Interaction>,
        approver: Arc<dyn Approver>,
    ) -> Self {
        let hosts = Arc::new(FakeHostStore::new(gate.clone(), events.clone(), fixtures));
        let known_hosts = Arc::new(FakeKnownHosts::new(gate.clone(), &fixtures.known_hosts));
        let exec = ExecTable::demo();
        let sessions = Arc::new(FakeSessionManager::new(FakeSshDeps {
            hosts: hosts.clone(),
            known_hosts: known_hosts.clone(),
            interaction: Arc::clone(&interaction),
            events: events.clone(),
            exec: exec.clone(),
        }));
        let fs_world = FakeFsWorld::new();
        let fs = Arc::new(FakeRemoteFsFactory::new(
            sessions.clone(),
            hosts.clone(),
            fs_world.clone(),
        ));
        let transfers = Arc::new(FakeTransferEngine::new(fs_world.clone(), events.clone()));
        let forwards = Arc::new(FakeForwardManager::new(hosts.clone(), events.clone()));
        let audit = Arc::new(FakeAuditLog::new(gate.clone(), events.clone()));
        let agent = Arc::new(FakeAgentService::new(FakeAgentDeps {
            hosts: hosts.clone(),
            sessions: sessions.clone(),
            fs: fs.clone(),
            transfers: transfers.clone(),
            forwards: forwards.clone(),
            audit: audit.clone(),
            approver: Arc::clone(&approver),
            events: events.clone(),
        }));
        Self {
            vault: Arc::new(FakeVault::new(gate.clone(), events.clone())),
            identities: Arc::new(FakeIdentityStore::new(gate, &fixtures.identities)),
            settings: Arc::new(FakeSettingsStore::new(Settings::default(), events)),
            hosts,
            known_hosts,
            audit,
            sessions,
            fs_world,
            fs,
            transfers,
            forwards,
            agent,
            exec,
            interaction,
            approver,
        }
    }

    /// Remote files, the auto-start forwards and a few audit records, so every panel has data.
    pub(super) fn seed(&self, fixtures: &Fixtures) {
        self.fs_world.seed_demo(&fixtures.hosts);
        for (id, spec) in fixtures.forwards.iter().filter(|(_, spec)| spec.auto_start) {
            self.forwards.insert_listening(*id, spec.clone());
        }
        let Some(host) = fixtures.hosts.first() else {
            return;
        };
        for (tool, args, outcome) in [
            (ToolName::HostStatus, "", AuditOutcome::Ok),
            (ToolName::Exec, "systemctl status nginx", AuditOutcome::Ok),
            (
                ToolName::Exec,
                "rm -rf /srv/www",
                AuditOutcome::DeniedByUser,
            ),
        ] {
            let record = NewAuditEntry {
                at: fixture_time(),
                client: "claude-code".to_owned(),
                tool: tool.as_str().to_owned(),
                hosts: vec![host.id],
                args_summary: args.to_owned(),
                outcome,
            };
            // Plain fixture data: encoding it for the MAC cannot fail.
            let _seeded = self.audit.append_unchecked(record);
        }
    }

    pub(super) fn into_fake_core(
        self,
        events: broadcast::Sender<CoreEvent>,
        terminals: FakeTerminalFactory,
    ) -> FakeCore {
        let core = Core {
            vault: self.vault.clone(),
            hosts: self.hosts.clone(),
            identities: self.identities.clone(),
            known_hosts: self.known_hosts.clone(),
            audit: self.audit.clone(),
            ssh_config: Arc::new(FakeSshConfigImporter::default()),
            settings: self.settings.clone(),
            sessions: self.sessions.clone(),
            fs: self.fs,
            transfers: self.transfers.clone(),
            forwards: self.forwards.clone(),
            terminals: Arc::new(terminals),
            tui_profiles: Arc::new(FakeTuiProfiles::default()),
            local_shells: Arc::new(FakeLocalShells::new(self.exec.clone())),
            agent: self.agent.clone(),
            events,
        };
        FakeCore {
            core,
            vault: self.vault,
            hosts: self.hosts,
            identities: self.identities,
            known_hosts: self.known_hosts,
            audit: self.audit,
            settings: self.settings,
            sessions: self.sessions,
            fs_world: self.fs_world,
            transfers: self.transfers,
            forwards: self.forwards,
            agent: self.agent,
            exec: self.exec,
            interaction: self.interaction,
            approver: self.approver,
        }
    }
}
