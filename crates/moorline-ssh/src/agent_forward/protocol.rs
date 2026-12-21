//! The SSH agent protocol (draft-miller-ssh-agent): framing and the few messages the forwarded
//! agent answers.

use std::io;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

pub(crate) const FAILURE: u8 = 5;
pub(crate) const SUCCESS: u8 = 6;
pub(crate) const REQUEST_IDENTITIES: u8 = 11;
const IDENTITIES_ANSWER: u8 = 12;
pub(crate) const SIGN_REQUEST: u8 = 13;
const SIGN_RESPONSE: u8 = 14;
pub(crate) const EXTENSION: u8 = 27;
pub(crate) const RSA_SHA2_256: u32 = 2;
pub(crate) const RSA_SHA2_512: u32 = 4;
const SESSION_BIND: &[u8] = b"session-bind@openssh.com";
/// Largest message accepted, like OpenSSH's agent.
const MAX_FRAME: usize = 256 * 1024;

/// One message body (without its length).
pub(crate) async fn read_frame<R: AsyncRead + Unpin>(reader: &mut R) -> io::Result<Vec<u8>> {
    let len = usize::try_from(reader.read_u32().await?).unwrap_or(usize::MAX);
    if len == 0 || len > MAX_FRAME {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "bad agent message length",
        ));
    }
    let mut body = vec![0u8; len];
    reader.read_exact(&mut body).await?;
    Ok(body)
}

pub(crate) async fn write_frame<W: AsyncWrite + Unpin>(
    writer: &mut W,
    body: &[u8],
) -> io::Result<()> {
    let len = u32::try_from(body.len()).map_err(|_| io::Error::other("agent message too long"))?;
    writer.write_all(&len.to_be_bytes()).await?;
    writer.write_all(body).await?;
    writer.flush().await
}

/// Reads SSH wire types from a message body.
pub(crate) struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    pub(crate) fn new(body: &'a [u8]) -> Self {
        Self(body)
    }

    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, rest) = (self.0.get(..n)?, self.0.get(n..)?);
        self.0 = rest;
        Some(head)
    }

    pub(crate) fn u8(&mut self) -> Option<u8> {
        self.take(1)?.first().copied()
    }

    pub(crate) fn u32(&mut self) -> Option<u32> {
        let bytes: [u8; 4] = self.take(4)?.try_into().ok()?;
        Some(u32::from_be_bytes(bytes))
    }

    pub(crate) fn string(&mut self) -> Option<&'a [u8]> {
        let len = usize::try_from(self.u32()?).ok()?;
        self.take(len)
    }
}

pub(crate) fn put_string(out: &mut Vec<u8>, bytes: &[u8]) {
    let len = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(bytes);
}

/// `IDENTITIES_ANSWER` for `(key blob, comment)` pairs.
pub(crate) fn identities_answer<'a>(
    keys: impl ExactSizeIterator<Item = (&'a [u8], &'a str)>,
) -> Vec<u8> {
    let mut out = vec![IDENTITIES_ANSWER];
    let count = u32::try_from(keys.len()).unwrap_or(u32::MAX);
    out.extend_from_slice(&count.to_be_bytes());
    for (blob, comment) in keys {
        put_string(&mut out, blob);
        put_string(&mut out, comment.as_bytes());
    }
    out
}

/// A `SIGN_REQUEST` body (after the type byte).
pub(crate) struct SignRequest<'a> {
    pub blob: &'a [u8],
    pub data: &'a [u8],
    pub flags: u32,
}

pub(crate) fn sign_request(body: &[u8]) -> Option<SignRequest<'_>> {
    let mut reader = Reader::new(body);
    Some(SignRequest {
        blob: reader.string()?,
        data: reader.string()?,
        flags: reader.u32()?,
    })
}

/// `SIGN_RESPONSE` carrying an encoded signature (`string algorithm, string bytes`).
pub(crate) fn sign_response(signature: &[u8]) -> Vec<u8> {
    let mut out = vec![SIGN_RESPONSE];
    put_string(&mut out, signature);
    out
}

/// `session-bind@openssh.com`: the client tells which server it is talking to.
pub(crate) struct SessionBind<'a> {
    pub host_key: &'a [u8],
    pub session_id: &'a [u8],
    pub signature: &'a [u8],
}

/// Whether an `EXTENSION` body names `session-bind@openssh.com`, well formed or not.
pub(crate) fn is_session_bind(body: &[u8]) -> bool {
    Reader::new(body).string() == Some(SESSION_BIND)
}

/// The session binding in an `EXTENSION` body, `None` for any other extension.
pub(crate) fn session_bind(body: &[u8]) -> Option<SessionBind<'_>> {
    let mut reader = Reader::new(body);
    if reader.string()? != SESSION_BIND {
        return None;
    }
    let bind = SessionBind {
        host_key: reader.string()?,
        session_id: reader.string()?,
        signature: reader.string()?,
    };
    reader.u8()?;
    Some(bind)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sign_requests_parse_and_responses_encode() {
        let mut body = Vec::new();
        put_string(&mut body, b"blob");
        put_string(&mut body, b"data");
        body.extend_from_slice(&RSA_SHA2_512.to_be_bytes());
        let request = sign_request(&body).unwrap();
        assert_eq!(
            (request.blob, request.data, request.flags),
            (&b"blob"[..], &b"data"[..], 4)
        );
        assert!(sign_request(&body[..body.len() - 1]).is_none());
        assert_eq!(
            sign_response(b"sig"),
            [SIGN_RESPONSE, 0, 0, 0, 3, b's', b'i', b'g']
        );
    }

    #[test]
    fn identities_answers_list_every_key() {
        let keys = [(&b"k1"[..], "one"), (&b"k2"[..], "")];
        let answer = identities_answer(keys.into_iter());
        let mut reader = Reader::new(&answer);
        assert_eq!(reader.u8(), Some(IDENTITIES_ANSWER));
        assert_eq!(reader.u32(), Some(2));
        assert_eq!(reader.string(), Some(&b"k1"[..]));
        assert_eq!(reader.string(), Some(&b"one"[..]));
    }

    #[test]
    fn only_session_bind_extensions_parse() {
        let mut body = Vec::new();
        put_string(&mut body, SESSION_BIND);
        for part in [&b"key"[..], b"sid", b"sig"] {
            put_string(&mut body, part);
        }
        body.push(0);
        let bind = session_bind(&body).unwrap();
        assert_eq!((bind.host_key, bind.session_id), (&b"key"[..], &b"sid"[..]));
        let mut other = Vec::new();
        put_string(&mut other, b"query");
        assert!(session_bind(&other).is_none());
    }

    #[tokio::test]
    async fn frames_round_trip_and_oversized_ones_fail() {
        let (mut a, mut b) = tokio::io::duplex(64);
        write_frame(&mut a, b"hello").await.unwrap();
        assert_eq!(read_frame(&mut b).await.unwrap(), b"hello");
        a.write_all(&u32::MAX.to_be_bytes()).await.unwrap();
        assert!(read_frame(&mut b).await.is_err());
    }
}
