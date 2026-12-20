//! One live connection to a host: the russh handle of its last hop, the jump hops it rides on,
//! and what commands and shells need to know about the host.

use crate::agent_forward::ForwardedAgent;
use crate::client::{RemoteForwards, ServerChannels, SshHandle};
use crate::exec::{self, Probe, Setup};
use moorline_api::KResult;
use moorline_api::model::Host;
use moorline_api::shell::{EnvName, RemotePath};
use russh::Disconnect;
use std::collections::BTreeMap;
use std::sync::Arc;
use tokio::sync::OnceCell;

pub(crate) struct Connection {
    pub handle: SshHandle,
    /// Outermost first; kept so their channels stay open under the last hop.
    jumps: Vec<SshHandle>,
    pub server_version: String,
    pub forwards: Arc<RemoteForwards>,
    /// The forwarded agent, when the host forwards it; shells ask the server for it.
    pub agent: Option<Arc<ForwardedAgent>>,
    /// The host's `env` with valid names, exported before every command.
    pub host_env: Vec<(EnvName, String)>,
    /// The whole host `env`, sent as SSH `env` requests when a shell opens.
    pub shell_env: Vec<(String, String)>,
    pub startup_command: Option<String>,
    probe: OnceCell<Probe>,
}

impl Connection {
    pub(crate) fn new(
        handle: SshHandle,
        jumps: Vec<SshHandle>,
        server_version: String,
        channels: ServerChannels,
        host: &Host,
    ) -> Self {
        let host_env = host
            .env
            .iter()
            .filter_map(|(name, value)| Some((EnvName::new(name.as_str()).ok()?, value.clone())))
            .collect();
        Self {
            handle,
            jumps,
            server_version,
            forwards: channels.forwards,
            agent: channels.agent,
            host_env,
            shell_env: host
                .env
                .iter()
                .map(|(n, v)| (n.clone(), v.clone()))
                .collect(),
            startup_command: host
                .startup_command
                .clone()
                .filter(|c| !c.trim().is_empty()),
            probe: OnceCell::new(),
        }
    }

    /// The host's platform and OS name, learned on the first command.
    pub(crate) async fn probe(&self) -> &Probe {
        self.probe
            .get_or_init(|| exec::probe(&self.handle, &self.server_version))
            .await
    }

    /// The OS name: from the probe once a command ran, else from the banner.
    pub(crate) fn remote_os(&self) -> Option<String> {
        match self.probe.get() {
            Some(probe) => probe.remote_os.clone(),
            None => exec::os_from_banner(&self.server_version),
        }
    }

    /// The exec line for `command` on this host.
    pub(crate) async fn command_line(
        &self,
        command: &str,
        cwd: Option<&RemotePath>,
        env: &BTreeMap<EnvName, String>,
    ) -> KResult<String> {
        let platform = self.probe().await.platform;
        let setup = Setup {
            cwd,
            host_env: &self.host_env,
            env: env
                .iter()
                .map(|(name, value)| (name, value.as_str()))
                .collect(),
        };
        exec::command_line(platform, command, &setup)
    }

    /// Says goodbye on every hop, last hop first.
    pub(crate) async fn close(&self) {
        let handles = std::iter::once(&self.handle).chain(self.jumps.iter().rev());
        for handle in handles {
            let _already_gone_is_fine =
                handle.disconnect(Disconnect::ByApplication, "", "en").await;
        }
    }
}
