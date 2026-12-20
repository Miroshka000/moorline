use super::HostRef;
use crate::forward::ForwardKind;
use crate::ids::ForwardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ForwardOpenReq {
    pub host: HostRef,
    pub kind: ForwardKind,
    /// Default `DEFAULT_FORWARD_TTL_MINUTES`, at most `MAX_FORWARD_TTL_MINUTES`.
    pub ttl_minutes: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct ForwardListReq {}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ForwardCloseReq {
    pub forward: ForwardId,
}
