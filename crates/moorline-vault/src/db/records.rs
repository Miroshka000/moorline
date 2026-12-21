//! Sealed records: JSON (or raw bytes) sealed by the record cipher, one row per id. Deleting
//! leaves a tombstone (`deleted = 1`, no data) for future sync.

use super::{Table, now_millis};
use crate::crypto::RecordCipher;
use crate::error::{VResult, VaultError, json_error};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use serde::de::DeserializeOwned;
use zeroize::Zeroizing;

/// Seals `plaintext` into row `id`, creating it or replacing it (also a tombstone).
pub(crate) fn put_bytes(
    conn: &Connection,
    cipher: &RecordCipher,
    table: Table,
    id: &str,
    plaintext: &[u8],
) -> VResult<()> {
    let blob = cipher.seal(table.name(), id, plaintext)?;
    let sql = format!(
        "INSERT INTO {} (id, updated_at, deleted, data) VALUES (?1, ?2, 0, ?3) \
         ON CONFLICT(id) DO UPDATE SET updated_at = excluded.updated_at, deleted = 0, data = excluded.data",
        table.name()
    );
    conn.execute(&sql, params![id, now_millis(), blob])?;
    Ok(())
}

/// Seals `value` as JSON into row `id`.
pub(crate) fn put<T: Serialize>(
    conn: &Connection,
    cipher: &RecordCipher,
    table: Table,
    id: &str,
    value: &T,
) -> VResult<()> {
    let json = serde_json::to_vec(value).map_err(|e| json_error(table.name(), &e))?;
    put_bytes(conn, cipher, table, id, &Zeroizing::new(json))
}

/// The plaintext of live row `id`.
pub(crate) fn get_bytes(
    conn: &Connection,
    cipher: &RecordCipher,
    table: Table,
    id: &str,
) -> VResult<Option<Zeroizing<Vec<u8>>>> {
    let sql = format!(
        "SELECT data FROM {} WHERE id = ?1 AND deleted = 0",
        table.name()
    );
    let blob: Option<Option<Vec<u8>>> = conn.query_row(&sql, [id], |row| row.get(0)).optional()?;
    blob.map(|blob| open_blob(cipher, table, id, blob.as_deref()))
        .transpose()
}

/// Live row `id` decoded from JSON.
pub(crate) fn get<T: DeserializeOwned>(
    conn: &Connection,
    cipher: &RecordCipher,
    table: Table,
    id: &str,
) -> VResult<Option<T>> {
    get_bytes(conn, cipher, table, id)?
        .map(|plaintext| decode(table, id, &plaintext))
        .transpose()
}

/// Every live row of `table`, by id. A row that fails authentication is skipped with a warning:
/// one damaged record must not hide the rest (a row deleted from the file is not detectable
/// either; the audit log has its own chain for that).
pub(crate) fn list<T: DeserializeOwned>(
    conn: &Connection,
    cipher: &RecordCipher,
    table: Table,
) -> VResult<Vec<(String, T)>> {
    let sql = format!(
        "SELECT id, data FROM {} WHERE deleted = 0 ORDER BY id",
        table.name()
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, Option<Vec<u8>>>(1)?))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (id, blob) = row?;
        let value = open_blob(cipher, table, &id, blob.as_deref())
            .and_then(|plaintext| decode(table, &id, &plaintext));
        match value {
            Ok(value) => out.push((id, value)),
            Err(VaultError::Corrupt(reason)) => {
                tracing::warn!(table = table.name(), %id, %reason, "skipping a damaged vault record");
            }
            Err(error) => return Err(error),
        }
    }
    Ok(out)
}

/// Whether live row `id` exists, without opening it.
pub(crate) fn exists(conn: &Connection, table: Table, id: &str) -> VResult<bool> {
    let sql = format!(
        "SELECT EXISTS(SELECT 1 FROM {} WHERE id = ?1 AND deleted = 0)",
        table.name()
    );
    Ok(conn.query_row(&sql, [id], |row| row.get(0))?)
}

/// Turns live row `id` into a tombstone; `false` when there was no live row.
pub(crate) fn delete(conn: &Connection, table: Table, id: &str) -> VResult<bool> {
    let sql = format!(
        "UPDATE {} SET deleted = 1, data = NULL, updated_at = ?2 WHERE id = ?1 AND deleted = 0",
        table.name()
    );
    Ok(conn.execute(&sql, params![id, now_millis()])? == 1)
}

fn open_blob(
    cipher: &RecordCipher,
    table: Table,
    id: &str,
    blob: Option<&[u8]>,
) -> VResult<Zeroizing<Vec<u8>>> {
    let blob = blob
        .ok_or_else(|| VaultError::Corrupt(format!("record {}/{id} has no data", table.name())))?;
    cipher.open(table.name(), id, blob)
}

fn decode<T: DeserializeOwned>(table: Table, id: &str, plaintext: &[u8]) -> VResult<T> {
    serde_json::from_slice(plaintext)
        .map_err(|e| json_error(&format!("record {}/{id}", table.name()), &e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    fn setup() -> (tempfile::TempDir, Db, RecordCipher) {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(dir.path()).unwrap();
        let cipher = RecordCipher::new(Zeroizing::new([9u8; 32]));
        (dir, db, cipher)
    }

    #[test]
    fn put_get_list_delete() {
        let (_dir, db, c) = setup();
        db.with(|conn| {
            put(conn, &c, Table::Snippets, "b", &"two")?;
            put(conn, &c, Table::Snippets, "a", &"one")?;
            put(conn, &c, Table::Snippets, "a", &"uno")?;
            assert_eq!(
                get::<String>(conn, &c, Table::Snippets, "a")?.as_deref(),
                Some("uno")
            );
            let all: Vec<(String, String)> = list(conn, &c, Table::Snippets)?;
            assert_eq!(
                all,
                [("a".into(), "uno".into()), ("b".into(), "two".into())]
            );
            assert!(delete(conn, Table::Snippets, "a")?);
            assert!(!delete(conn, Table::Snippets, "a")?);
            assert!(get::<String>(conn, &c, Table::Snippets, "a")?.is_none());
            put(conn, &c, Table::Snippets, "a", &"back")?;
            assert_eq!(list::<String>(conn, &c, Table::Snippets)?.len(), 2);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn a_damaged_row_is_skipped_in_lists_and_refused_by_id() {
        let (_dir, db, c) = setup();
        db.with(|conn| {
            put(conn, &c, Table::Groups, "good", &1)?;
            put(conn, &c, Table::Groups, "bad", &2)?;
            conn.execute(
                "UPDATE groups SET data = (SELECT data FROM groups WHERE id = 'good') WHERE id = 'bad'",
                [],
            )?;
            let all: Vec<(String, i32)> = list(conn, &c, Table::Groups)?;
            assert_eq!(all, [("good".to_owned(), 1)]);
            assert!(matches!(
                get::<i32>(conn, &c, Table::Groups, "bad"),
                Err(VaultError::Corrupt(_))
            ));
            Ok(())
        })
        .unwrap();
    }
}
