//! Secrets never implement `Debug`/`Display` with their contents and are zeroized on drop.
//! Rule: a `Secret` must never be serialized into an event, a log line, an IPC message or an
//! agent tool result. Only `moorline-vault` creates them, only `moorline-ssh` consumes them, and
//! the keys page shows one to the user on request.

use zeroize::{Zeroize, ZeroizeOnDrop};

#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct Secret(String);

impl Secret {
    pub fn new(s: String) -> Self {
        Self(s)
    }
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(***)")
    }
}

#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct SecretBytes(Vec<u8>);

impl SecretBytes {
    pub fn new(b: Vec<u8>) -> Self {
        Self(b)
    }
    pub fn expose(&self) -> &[u8] {
        &self.0
    }
}

impl std::fmt::Debug for SecretBytes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SecretBytes(***)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Serialize;
    use serde::de::DeserializeOwned;
    use static_assertions::assert_not_impl_any;
    use std::fmt::Display;

    // A secret can never be serialized into an event, IPC frame or tool result, nor printed.
    assert_not_impl_any!(Secret: Serialize, DeserializeOwned, Display);
    assert_not_impl_any!(SecretBytes: Serialize, DeserializeOwned, Display);

    #[test]
    fn debug_hides_the_value() {
        assert_eq!(
            format!("{:?}", Secret::new("hunter2".into())),
            "Secret(***)"
        );
        assert_eq!(
            format!("{:?}", SecretBytes::new(vec![1, 2])),
            "SecretBytes(***)"
        );
    }
}
