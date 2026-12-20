use super::Table;
use crate::error::{VResult, VaultError};
use rusqlite::{Connection, Transaction, TransactionBehavior};

/// `PRAGMA user_version` this build writes and reads.
pub(crate) const SCHEMA_VERSION: i64 = 1;

/// Brings the file to [`SCHEMA_VERSION`] inside one write transaction, so two processes opening a
/// new file at once create the tables once.
pub(crate) fn migrate(conn: &mut Connection) -> VResult<()> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let version: i64 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
    match version {
        0 => {
            create_v1(&tx)?;
            tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        }
        SCHEMA_VERSION => {}
        newer if newer > SCHEMA_VERSION => {
            return Err(VaultError::Invalid(format!(
                "the vault was written by a newer Moorline (schema {newer})"
            )));
        }
        other => {
            return Err(VaultError::Corrupt(format!(
                "unknown schema version {other}"
            )));
        }
    }
    tx.commit()?;
    Ok(())
}

fn create_v1(tx: &Transaction<'_>) -> VResult<()> {
    let mut sql = String::from(
        "CREATE TABLE meta (key TEXT PRIMARY KEY NOT NULL, value BLOB NOT NULL) STRICT;\n\
         CREATE TABLE audit (seq INTEGER PRIMARY KEY NOT NULL, mac TEXT NOT NULL, data BLOB NOT NULL) STRICT;\n",
    );
    for table in Table::ALL {
        sql.push_str(&format!(
            "CREATE TABLE {} (id TEXT PRIMARY KEY NOT NULL, updated_at INTEGER NOT NULL, \
             deleted INTEGER NOT NULL DEFAULT 0, data BLOB) STRICT;\n",
            table.name()
        ));
    }
    tx.execute_batch(&sql)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tables(conn: &Connection) -> Vec<String> {
        let mut stmt = conn
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
            .unwrap();
        stmt.query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    #[test]
    fn creates_every_table_once() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn).unwrap();
        migrate(&mut conn).unwrap();
        let mut expected: Vec<String> = Table::ALL.iter().map(|t| t.name().to_owned()).collect();
        expected.extend(["audit".to_owned(), "meta".to_owned()]);
        expected.sort();
        assert_eq!(tables(&conn), expected);
    }

    #[test]
    fn refuses_a_newer_schema() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "user_version", SCHEMA_VERSION + 1)
            .unwrap();
        assert!(matches!(migrate(&mut conn), Err(VaultError::Invalid(_))));
    }
}
