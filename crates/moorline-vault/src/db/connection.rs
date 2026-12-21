use super::schema::migrate;
use crate::error::VResult;
use moorline_api::paths::VAULT_FILE_NAME;
use rusqlite::{Connection, OpenFlags};
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// How long a write waits for another process (the GUI and a headless instance share the file):
/// about this many retries of [`BUSY_RETRY_MICROS`] each.
const BUSY_RETRIES: i32 = 4_000;
/// Pause between retries of a busy database, jittered so two waiting processes do not retry in
/// step. SQLite's own handler backs off to 100 ms, which lets a process that writes in a burst
/// starve the other one.
const BUSY_RETRY_MICROS: std::ops::Range<u64> = 1_000..4_000;

/// The one connection of this process to `vault.sqlite`. Used only on blocking threads; the
/// mutex is never held across an `.await`.
pub(crate) struct Db {
    conn: Mutex<Connection>,
}

impl Db {
    /// Opens or creates `<dir>/vault.sqlite` (owner-only on Unix), sets the pragmas and migrates.
    pub(crate) fn open(dir: &Path) -> VResult<Self> {
        create_private_dir(dir)?;
        let path = dir.join(VAULT_FILE_NAME);
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let mut conn = Connection::open_with_flags(&path, flags)?;
        restrict_to_owner(&path)?;
        conn.busy_handler(Some(retry_while_busy))?;
        configure(&conn)?;
        migrate(&mut conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// Runs `f` on the connection. Blocking: call it from a blocking thread.
    pub(crate) fn with<T>(&self, f: impl FnOnce(&mut Connection) -> VResult<T>) -> VResult<T> {
        f(&mut self.lock())
    }

    fn lock(&self) -> MutexGuard<'_, Connection> {
        // A panic mid-call leaves no open transaction behind: rusqlite rolls it back on drop.
        self.conn.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// SQLite busy handler: `true` retries after a short pause, `false` gives up with `SQLITE_BUSY`.
fn retry_while_busy(attempt: i32) -> bool {
    if attempt >= BUSY_RETRIES {
        return false;
    }
    std::thread::sleep(Duration::from_micros(rand::random_range(BUSY_RETRY_MICROS)));
    true
}

/// WAL lets readers and the other process's writer go on together; FULL sync keeps the audit
/// chain on disk; secure_delete overwrites what deleted rows held; trusted_schema off keeps a
/// tampered file's schema from calling functions.
fn configure(conn: &Connection) -> VResult<()> {
    conn.pragma_update_and_check(None, "journal_mode", "WAL", |row| row.get::<_, String>(0))?;
    conn.pragma_update(None, "synchronous", "FULL")?;
    conn.pragma_update(None, "secure_delete", "ON")?;
    conn.pragma_update(None, "trusted_schema", "OFF")?;
    Ok(())
}

fn create_private_dir(dir: &Path) -> VResult<()> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(dir)?;
    Ok(())
}

/// Unix: `0600`. Windows: the per-user data folder already allows only its owner.
fn restrict_to_owner(path: &Path) -> VResult<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_a_new_file_in_wal_mode_and_reopens_it() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("a").join("b");
        let db = Db::open(&nested).unwrap();
        let mode: String = db
            .with(|c| Ok(c.pragma_query_value(None, "journal_mode", |r| r.get(0))?))
            .unwrap();
        assert_eq!(mode, "wal");
        drop(db);
        assert!(nested.join(VAULT_FILE_NAME).is_file());
        Db::open(&nested).unwrap();
    }
}
