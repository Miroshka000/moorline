use super::{HostRef, MAX_FORWARD_TTL_MINUTES};
use crate::forward::ForwardKind;
use crate::ids::ForwardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ForwardOpenReq {
    pub host: HostRef,
    pub kind: ForwardKind,
    /// Minutes before the forward closes itself.
    #[serde(default = "super::limits::default_forward_ttl_minutes")]
    #[schemars(range(min = 1, max = MAX_FORWARD_TTL_MINUTES))]
    pub ttl_minutes: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct ForwardListReq {}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ForwardCloseReq {
    pub forward: ForwardId,
}
