use super::{restrict_to_owner, write_private};
use moorline_api::paths::TOKEN_FILE_NAME;
use std::io;
use std::path::{Path, PathBuf};

/// Random bytes in a bridge token (hex-encoded in the file).
const TOKEN_BYTES: usize = 32;

/// What [`AgentTokenFile::ensure`] found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenState {
    Existing,
    /// There was no token or it was malformed: a new one was written.
    Created,
}

/// `<config_dir>/agent.token`: the secret the bridge presents in `Hello`. The app creates it,
/// rotates it on demand and never shows, logs or sends it anywhere else.
#[derive(Debug, Clone)]
pub struct AgentTokenFile {
    path: PathBuf,
}

impl AgentTokenFile {
    /// The token file in `config_dir`.
    pub fn new(config_dir: &Path) -> Self {
        Self {
            path: config_dir.join(TOKEN_FILE_NAME),
        }
    }

    /// Where the token file is.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Makes sure a well-formed, owner-only token exists.
    pub fn ensure(&self) -> io::Result<TokenState> {
        match std::fs::read(&self.path) {
            Ok(contents) if is_well_formed(&contents) => {
                restrict_to_owner(&self.path)?;
                Ok(TokenState::Existing)
            }
            Ok(_) => self.rotate().map(|()| TokenState::Created),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                self.rotate().map(|()| TokenState::Created)
            }
            Err(e) => Err(e),
        }
    }

    /// Writes a new token. Bridges holding the old one are refused until they reconnect.
    pub fn rotate(&self) -> io::Result<()> {
        let bytes: [u8; TOKEN_BYTES] = rand::random();
        write_private(&self.path, hex::encode(bytes).as_bytes())
    }
}

fn is_well_formed(contents: &[u8]) -> bool {
    contents.len() == TOKEN_BYTES * 2 && contents.iter().all(u8::is_ascii_hexdigit)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token_of(file: &AgentTokenFile) -> Option<Vec<u8>> {
        std::fs::read(file.path()).ok()
    }

    #[test]
    fn a_token_is_created_once_and_then_kept() {
        let dir = tempfile::tempdir().expect("a scratch folder");
        let file = AgentTokenFile::new(dir.path());
        assert_eq!(file.ensure().ok(), Some(TokenState::Created));
        let first = token_of(&file);
        assert!(first.as_deref().is_some_and(is_well_formed));
        assert_eq!(file.ensure().ok(), Some(TokenState::Existing));
        assert_eq!(token_of(&file), first);
    }

    #[test]
    fn rotation_replaces_the_token() {
        let dir = tempfile::tempdir().expect("a scratch folder");
        let file = AgentTokenFile::new(dir.path());
        file.ensure().ok();
        let before = token_of(&file);
        assert!(file.rotate().is_ok());
        assert_ne!(token_of(&file), before);
    }

    #[test]
    fn a_malformed_token_is_replaced() {
        let dir = tempfile::tempdir().expect("a scratch folder");
        let file = AgentTokenFile::new(dir.path());
        std::fs::write(file.path(), b"guessable").ok();
        assert_eq!(file.ensure().ok(), Some(TokenState::Created));
        assert!(token_of(&file).as_deref().is_some_and(is_well_formed));
    }
}
