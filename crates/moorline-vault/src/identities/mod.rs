//! `IdentityStore` and `SecretSource` over the same records: identities in `identities`, their key
//! material and passwords in `secrets` (same id).

mod identity_store;
mod material;
mod prepare;
mod secret_source;
