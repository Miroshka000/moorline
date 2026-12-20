//! [`AgentToken`]: the random secret a bridge presents in `Hello`.

use crate::platform::restrict_to_owner;
use crate::private_file;
use moorline_api::paths::TOKEN_FILE_NAME;
use moorline_api::{KError, KResult};
use sha2::{Digest, Sha256};
use std::fmt;
use std::io;
use std::path::Path;
use zeroize::Zeroizing;

/// Random bytes in a new token; the file holds them as hex.
const TOKEN_BYTES: usize = 32;
/// Longest token accepted from the file.
const MAX_TOKEN_CHARS: usize = 1024;

/// The bridge token. It has no `Display`, `Debug` hides it, and two tokens compare only through
/// [`AgentToken::matches`], in constant time.
#[derive(Clone)]
pub struct AgentToken(Zeroizing<String>);

impl AgentToken {
    /// A new random token (32 bytes from the OS-seeded CSPRNG).
    pub fn generate() -> Self {
        let mut bytes = Zeroizing::new([0u8; TOKEN_BYTES]);
        rand::fill(&mut bytes[..]);
        Self(Zeroizing::new(hex::encode(&bytes[..])))
    }

    /// The token in `<config_dir>/agent.token` (`config_dir` is `<config>/moorline`, as in
    /// `CoreConfig`). The bridge reads it before every connect, so a rotated token is picked up.
    pub async fn load(config_dir: &Path) -> KResult<Self> {
        let path = config_dir.join(TOKEN_FILE_NAME);
        blocking(move || match std::fs::read_to_string(&path) {
            Ok(text) => Self::parse(&text),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Err(KError::NotFound(
                "agent token: start the Moorline app once".to_owned(),
            )),
            Err(e) => Err(file_error(&path, e)),
        })
        .await
    }

    /// The app at start: the existing token, or a new one if there is none (or it is malformed).
    /// Two processes starting at once end up with the same token. The file is (made) private to
    /// this user.
    pub async fn load_or_create(config_dir: &Path) -> KResult<Self> {
        let dir = config_dir.to_owned();
        blocking(move || {
            std::fs::create_dir_all(&dir).map_err(|e| file_error(&dir, e))?;
            let path = dir.join(TOKEN_FILE_NAME);
            let fresh = Self::generate();
            match private_file::create_new(&path, fresh.expose().as_bytes()) {
                Ok(()) => Ok(fresh),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Self::existing(&path),
                Err(e) => Err(file_error(&path, e)),
            }
        })
        .await
    }

    /// Settings → Agents: a new token replaces the old one in the file. Hand it to
    /// `ServerControl::set_token`, which drops bridges that used the old one.
    pub async fn rotate(config_dir: &Path) -> KResult<Self> {
        let path = config_dir.join(TOKEN_FILE_NAME);
        blocking(move || Self::replace(&path)).await
    }

    /// The token already on disk, kept private; a malformed one is replaced.
    fn existing(path: &Path) -> KResult<Self> {
        let text = std::fs::read_to_string(path).map_err(|e| file_error(path, e))?;
        restrict_to_owner(path).map_err(|e| file_error(path, e))?;
        Self::parse(&text).or_else(|_| {
            tracing::warn!("{TOKEN_FILE_NAME} was malformed: writing a new one");
            Self::replace(path)
        })
    }

    fn replace(path: &Path) -> KResult<Self> {
        let fresh = Self::generate();
        private_file::replace(path, fresh.expose().as_bytes()).map_err(|e| file_error(path, e))?;
        Ok(fresh)
    }

    /// Whether `presented` is this token. Both sides are hashed first, so the time taken does not
    /// depend on where they differ or on the token's length.
    pub fn matches(&self, presented: &str) -> bool {
        let expected = Sha256::digest(self.0.as_bytes());
        let given = Sha256::digest(presented.as_bytes());
        let difference = expected
            .iter()
            .zip(given.iter())
            .fold(0u8, |acc, (a, b)| acc | (a ^ b));
        std::hint::black_box(difference) == 0
    }

    /// The text that goes into `Hello`; nowhere else.
    pub(crate) fn expose(&self) -> &str {
        &self.0
    }

    fn parse(text: &str) -> KResult<Self> {
        let token = text.trim();
        let well_formed = !token.is_empty()
            && token.len() <= MAX_TOKEN_CHARS
            && token.chars().all(|c| c.is_ascii_graphic());
        if !well_formed {
            return Err(KError::Invalid(format!("{TOKEN_FILE_NAME} is malformed")));
        }
        Ok(Self(Zeroizing::new(token.to_owned())))
    }
}

impl fmt::Debug for AgentToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AgentToken(***)")
    }
}

fn file_error(path: &Path, error: io::Error) -> KError {
    KError::Io(format!("{}: {error}", path.display()))
}

/// Runs blocking file work off the async worker threads.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> KResult<T> + Send + 'static,
) -> KResult<T> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| KError::Internal(format!("token file task: {e}")))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_random_hex_and_hidden_from_debug() {
        let a = AgentToken::generate();
        let b = AgentToken::generate();
        assert_eq!(a.expose().len(), TOKEN_BYTES * 2);
        assert!(a.expose().chars().all(|c| c.is_ascii_hexdigit()));
        assert!(!a.matches(b.expose()));
        assert_eq!(format!("{a:?}"), "AgentToken(***)");
    }

    #[test]
    fn matching_needs_the_exact_token() {
        let token = AgentToken::parse("abc123").unwrap();
        assert!(token.matches("abc123"));
        for wrong in ["", "abc12", "abc1234", "ABC123", "abc123 "] {
            assert!(!token.matches(wrong), "{wrong:?}");
        }
    }

    #[test]
    fn malformed_files_are_refused() {
        assert_eq!(AgentToken::parse("  tok\n").unwrap().expose(), "tok");
        for bad in [
            "",
            " \n",
            "two words",
            "tab\there",
            &"x".repeat(MAX_TOKEN_CHARS + 1),
        ] {
            assert!(AgentToken::parse(bad).is_err(), "{bad:?}");
        }
    }

    #[tokio::test]
    async fn the_app_creates_once_the_bridge_reads_and_rotation_replaces() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("moorline");
        assert!(matches!(
            AgentToken::load(&config).await,
            Err(KError::NotFound(_))
        ));
        let made = AgentToken::load_or_create(&config).await.unwrap();
        let again = AgentToken::load_or_create(&config).await.unwrap();
        assert!(again.matches(made.expose()));
        let read = AgentToken::load(&config).await.unwrap();
        assert!(read.matches(made.expose()));
        let rotated = AgentToken::rotate(&config).await.unwrap();
        assert!(!rotated.matches(made.expose()));
        assert!(
            AgentToken::load(&config)
                .await
                .unwrap()
                .matches(rotated.expose())
        );
    }

    #[tokio::test]
    async fn a_malformed_token_file_is_replaced_at_start() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(TOKEN_FILE_NAME), "").unwrap();
        assert!(AgentToken::load(dir.path()).await.is_err());
        let repaired = AgentToken::load_or_create(dir.path()).await.unwrap();
        let read = AgentToken::load(dir.path()).await.unwrap();
        assert!(read.matches(repaired.expose()));
    }

    #[tokio::test]
    async fn concurrent_first_starts_agree_on_one_token() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().to_owned();
        let starts: Vec<_> = (0..8)
            .map(|_| {
                let config = config.clone();
                tokio::spawn(async move { AgentToken::load_or_create(&config).await })
            })
            .collect();
        let mut tokens = Vec::new();
        for start in starts {
            tokens.push(start.await.unwrap().unwrap());
        }
        assert!(tokens.iter().all(|t| t.matches(tokens[0].expose())));
    }
}
