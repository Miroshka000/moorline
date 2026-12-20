//! Persisted domain objects. Owned by the vault (`moorline-vault` stores them, every record
//! encrypted), read by everyone. Secrets are NOT in here: identities reference secret material
//! that only the vault can decrypt (see [`crate::store::SecretSource`]).

mod audit;
mod group;
mod host;
mod identity;
mod known_host;
mod snippet;

pub use audit::*;
pub use group::*;
pub use host::*;
pub use identity::*;
pub use known_host::*;
pub use snippet::*;
