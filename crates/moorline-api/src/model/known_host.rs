use crate::ids::HostId;
use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A trusted host key. Keys of saved hosts are keyed by `host`, so two `10.0.0.5:22` behind
/// different bastions never collide; `endpoint` alone keys quick connections and imported entries.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KnownHost {
    #[serde(default)]
    pub host: Option<HostId>,
    /// `host:port` as seen on the wire (after jump resolution); shown to the user.
    pub endpoint: String,
    pub key_type: String,
    /// `SHA256:...`
    pub fingerprint: String,
    pub public_key: String,
    pub first_seen: DateTime<Utc>,
}
