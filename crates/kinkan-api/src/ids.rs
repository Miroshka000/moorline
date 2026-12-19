//! Typed ids. All are UUID v4 newtypes, serialized as plain strings.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

macro_rules! id_type {
    ($($(#[$m:meta])* $name:ident),* $(,)?) => {$(
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema)]
        #[serde(transparent)]
        pub struct $name(pub Uuid);
        impl $name {
            pub fn new() -> Self { Self(Uuid::new_v4()) }
        }
        impl Default for $name { fn default() -> Self { Self::new() } }
        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { self.0.fmt(f) }
        }
    )*};
}

id_type!(
    /// A saved host in the vault.
    HostId,
    /// A credential (key, password, certificate, agent reference).
    IdentityId,
    /// A folder of hosts.
    GroupId,
    /// A saved command snippet.
    SnippetId,
    /// One live, authenticated SSH connection (may be shared by many channels).
    SessionId,
    /// One interactive shell (pty) channel inside a session.
    ShellId,
    /// A file transfer job.
    TransferId,
    /// A port forward.
    ForwardId,
    /// A long-running agent job (exec that outlives its tool call).
    JobId,
    /// A pending human approval for an agent action.
    ApprovalId,
);
