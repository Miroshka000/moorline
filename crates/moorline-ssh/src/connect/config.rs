//! russh client settings of one hop.

use russh::keys::Algorithm;
use russh::{Preferred, SshId};
use std::borrow::Cow;
use std::time::Duration;

/// `SSH-2.0-Moorline_<major.minor.patch>`: the software version may not contain `-`.
const CLIENT_ID: &str = concat!(
    "SSH-2.0-Moorline_",
    env!("CARGO_PKG_VERSION_MAJOR"),
    ".",
    env!("CARGO_PKG_VERSION_MINOR"),
    ".",
    env!("CARGO_PKG_VERSION_PATCH")
);

/// Settings for a hop: keepalive every `keepalive` (`None` = off) with the idle limit left to
/// `connect::watch`, and the host key types already known for the host asked for first, so a
/// server with several keys shows the one we know.
pub(crate) fn client_config(
    keepalive: Option<Duration>,
    known_key_types: &[String],
) -> russh::client::Config {
    let mut preferred = Preferred::default();
    preferred.key = Cow::Owned(prefer_known(&preferred.key, known_key_types));
    russh::client::Config {
        client_id: SshId::Standard(Cow::Borrowed(CLIENT_ID)),
        keepalive_interval: keepalive,
        // Never give up on keepalive count: the watchdog cuts a silent connection.
        keepalive_max: 0,
        inactivity_timeout: None,
        preferred,
        nodelay: true,
        ..russh::client::Config::default()
    }
}

fn prefer_known(algorithms: &[Algorithm], known_key_types: &[String]) -> Vec<Algorithm> {
    let (known, rest): (Vec<Algorithm>, Vec<Algorithm>) = algorithms
        .iter()
        .cloned()
        .partition(|a| known_key_types.iter().any(|t| same_key_type(a, t)));
    known.into_iter().chain(rest).collect()
}

/// Whether host key algorithm `algorithm` signs with a key of type `key_type`
/// (`ssh-rsa` keys sign as `rsa-sha2-512` and `rsa-sha2-256` too).
fn same_key_type(algorithm: &Algorithm, key_type: &str) -> bool {
    match algorithm {
        Algorithm::Rsa { .. } => key_type == "ssh-rsa",
        other => other.as_str() == key_type,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_key_types_come_first_and_nothing_is_lost() {
        let default = Preferred::default().key.to_vec();
        let ordered = prefer_known(&default, &["ssh-rsa".to_owned()]);
        assert!(matches!(ordered[0], Algorithm::Rsa { .. }));
        assert_eq!(ordered.len(), default.len());
        let ed = prefer_known(&default, &["ssh-ed25519".to_owned()]);
        assert_eq!(ed[0], Algorithm::Ed25519);
        assert_eq!(prefer_known(&default, &[]), default);
    }

    #[test]
    fn the_client_id_is_a_valid_ssh_version() {
        assert!(CLIENT_ID.starts_with("SSH-2.0-Moorline_"));
        assert!(!CLIENT_ID["SSH-2.0-".len()..].contains(['-', ' ']));
        let config = client_config(Some(Duration::from_secs(15)), &[]);
        assert_eq!(config.keepalive_interval, Some(Duration::from_secs(15)));
        assert!(config.inactivity_timeout.is_none());
    }
}
