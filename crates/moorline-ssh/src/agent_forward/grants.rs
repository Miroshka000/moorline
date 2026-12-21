//! "Allow for N minutes" answers to forwarded-agent signatures: one key from one host.

use crate::sync::locked;
use moorline_api::ids::HostId;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;
use tokio::time::Instant;

/// Grants of the whole manager, so they outlive reconnects of the host.
#[derive(Default)]
pub(crate) struct AgentGrants {
    until: Mutex<HashMap<(HostId, String), Instant>>,
}

impl AgentGrants {
    pub(crate) fn allow(&self, host: HostId, fingerprint: &str, minutes: u32) {
        let until = Instant::now() + Duration::from_secs(u64::from(minutes) * 60);
        locked(&self.until).insert((host, fingerprint.to_owned()), until);
    }

    /// Whether `host` may still use `fingerprint` without a question; drops expired grants.
    pub(crate) fn allowed(&self, host: HostId, fingerprint: &str) -> bool {
        let now = Instant::now();
        let mut until = locked(&self.until);
        until.retain(|_, end| *end > now);
        until.contains_key(&(host, fingerprint.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn grants_cover_one_key_on_one_host_until_they_expire() {
        let grants = AgentGrants::default();
        let (host, other) = (HostId::new(), HostId::new());
        grants.allow(host, "SHA256:a", 10);
        assert!(grants.allowed(host, "SHA256:a"));
        assert!(!grants.allowed(host, "SHA256:b"));
        assert!(!grants.allowed(other, "SHA256:a"));
        tokio::time::advance(Duration::from_secs(10 * 60 + 1)).await;
        assert!(!grants.allowed(host, "SHA256:a"));
    }
}
