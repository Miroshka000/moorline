//! `session-bind@openssh.com`: which server the remote `ssh` says it talks to. The destination
//! is shown in a signature question only when the data to sign belongs to that very session.

use super::protocol::{self, Reader};
use russh::keys::signature::Verifier;
use russh::keys::ssh_key::Signature;
use russh::keys::{HashAlg, PublicKey};

/// `SSH_MSG_USERAUTH_REQUEST` (RFC 4252), the message a login signs.
const USERAUTH_REQUEST: u8 = 50;
const PUBLICKEY: &[u8] = b"publickey";
const PUBLICKEY_HOSTBOUND: &[u8] = b"publickey-hostbound-v00@openssh.com";

/// The last binding of one agent channel whose signature checked out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Binding {
    session_id: Vec<u8>,
    host_key: Vec<u8>,
    /// `SHA256:…` of the host key, what the question shows.
    fingerprint: String,
}

impl Binding {
    /// The binding in an `EXTENSION` body, if it is a `session-bind` the host key really
    /// signed; `Err` for a session-bind that does not verify, `Ok(None)` for other extensions.
    pub(crate) fn from_extension(body: &[u8]) -> Result<Option<Self>, BadBinding> {
        let Some(bind) = protocol::session_bind(body) else {
            return if protocol::is_session_bind(body) {
                Err(BadBinding)
            } else {
                Ok(None)
            };
        };
        let key = PublicKey::from_bytes(bind.host_key).map_err(|_| BadBinding)?;
        let signature = Signature::try_from(bind.signature).map_err(|_| BadBinding)?;
        key.key_data()
            .verify(bind.session_id, &signature)
            .map_err(|_| BadBinding)?;
        Ok(Some(Self {
            session_id: bind.session_id.to_vec(),
            host_key: bind.host_key.to_vec(),
            fingerprint: key.fingerprint(HashAlg::Sha256).to_string(),
        }))
    }

    /// The destination to show for signing `data`: only a user-auth request of the bound
    /// session (and, when hostbound, to the bound host key) names it.
    pub(crate) fn destination_for(&self, data: &[u8]) -> Option<String> {
        let UserAuth {
            session_id,
            host_key,
        } = user_auth(data)?;
        let same_host = host_key.is_none_or(|key| key == self.host_key);
        (session_id == self.session_id && same_host).then(|| self.fingerprint.clone())
    }
}

/// What a public-key login signs (RFC 4252 §7, OpenSSH's hostbound variant): the session and,
/// for a hostbound login, the server's host key.
struct UserAuth<'a> {
    session_id: &'a [u8],
    host_key: Option<&'a [u8]>,
}

/// The login request in data to sign; `None` for anything else (a commit, a file).
fn user_auth(data: &[u8]) -> Option<UserAuth<'_>> {
    let mut reader = Reader::new(data);
    let session_id = reader.string()?;
    if reader.u8()? != USERAUTH_REQUEST {
        return None;
    }
    let (_user, _service, method) = (reader.string()?, reader.string()?, reader.string()?);
    let _has_signature = reader.u8()?;
    let (_algorithm, _key) = (reader.string()?, reader.string()?);
    let host_key = match method {
        PUBLICKEY => None,
        PUBLICKEY_HOSTBOUND => Some(reader.string()?),
        _ => return None,
    };
    Some(UserAuth {
        session_id,
        host_key,
    })
}

/// A `session-bind` whose signature does not check out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BadBinding;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_forward::protocol::put_string;
    use moorline_testkit::env::{TestEnv, TestKey};
    use russh::keys::signature::Signer;
    use russh::keys::ssh_encoding::Encode;

    const HOSTBOUND: &[u8] = b"publickey-hostbound-v00@openssh.com";

    fn host_key() -> russh::keys::PrivateKey {
        let text = TestEnv::from_env().private_key(TestKey::Ed25519).unwrap();
        russh::keys::decode_secret_key(&text, None).unwrap()
    }

    fn extension(key: &russh::keys::PrivateKey, session_id: &[u8], signed: &[u8]) -> Vec<u8> {
        let signature: Signature = key.key_data().try_sign(signed).unwrap();
        let mut body = Vec::new();
        put_string(&mut body, b"session-bind@openssh.com");
        put_string(&mut body, &key.public_key().to_bytes().unwrap());
        put_string(&mut body, session_id);
        put_string(&mut body, &signature.encode_vec().unwrap());
        body.push(0);
        body
    }

    fn user_auth(session_id: &[u8], method: &[u8], host_key: Option<&[u8]>) -> Vec<u8> {
        let mut data = Vec::new();
        put_string(&mut data, session_id);
        data.push(USERAUTH_REQUEST);
        for part in [&b"tester"[..], b"ssh-connection", method] {
            put_string(&mut data, part);
        }
        data.push(1);
        put_string(&mut data, b"ssh-ed25519");
        put_string(&mut data, b"user key blob");
        if let Some(key) = host_key {
            put_string(&mut data, key);
        }
        data
    }

    #[test]
    fn the_destination_shows_only_for_the_bound_session() {
        let key = host_key();
        let blob = key.public_key().to_bytes().unwrap();
        let bound = Binding::from_extension(&extension(&key, b"sid-1", b"sid-1"))
            .unwrap()
            .unwrap();
        let fingerprint = key.public_key().fingerprint(HashAlg::Sha256).to_string();
        let shown = |data: Vec<u8>| bound.destination_for(&data);
        assert_eq!(
            shown(user_auth(b"sid-1", b"publickey", None)),
            Some(fingerprint.clone())
        );
        assert_eq!(
            shown(user_auth(b"sid-1", HOSTBOUND, Some(&blob))),
            Some(fingerprint)
        );
        assert_eq!(
            shown(user_auth(b"sid-2", b"publickey", None)),
            None,
            "another session"
        );
        assert_eq!(shown(user_auth(b"sid-1", HOSTBOUND, Some(b"other"))), None);
        assert_eq!(shown(b"git commit to sign".to_vec()), None, "not a login");
    }

    #[test]
    fn a_binding_that_does_not_verify_is_bad() {
        let key = host_key();
        let forged = extension(&key, b"sid-1", b"something else");
        assert_eq!(Binding::from_extension(&forged), Err(BadBinding));
        let mut other = Vec::new();
        put_string(&mut other, b"query");
        assert_eq!(Binding::from_extension(&other), Ok(None));
    }
}
