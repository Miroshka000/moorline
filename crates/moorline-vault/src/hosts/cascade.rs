//! Deletes that reach into other records, each in one write transaction.

use crate::crypto::RecordCipher;
use crate::db::{Table, records};
use crate::error::{VResult, VaultError};
use moorline_api::forward::ForwardSpec;
use moorline_api::ids::{GroupId, HostId};
use moorline_api::model::{Group, Host, KnownHost};
use rusqlite::{Connection, TransactionBehavior};

/// Deletes host `id` with its saved forwards and trusted host keys. Other hosts that jump through
/// it keep the reference and fail to connect, rather than silently going direct.
pub(super) fn delete_host(conn: &mut Connection, cipher: &RecordCipher, id: HostId) -> VResult<()> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if !records::delete(&tx, Table::Hosts, &id.to_string())? {
        return Err(VaultError::not_found("host", id));
    }
    for (row, spec) in records::list::<ForwardSpec>(&tx, cipher, Table::Forwards)? {
        if spec.host == id {
            records::delete(&tx, Table::Forwards, &row)?;
        }
    }
    for (row, entry) in records::list::<KnownHost>(&tx, cipher, Table::KnownHosts)? {
        if entry.host == Some(id) {
            records::delete(&tx, Table::KnownHosts, &row)?;
        }
    }
    tx.commit()?;
    Ok(())
}

/// Deletes group `id`: its hosts become ungrouped, its subgroups move up to its parent.
pub(super) fn delete_group(
    conn: &mut Connection,
    cipher: &RecordCipher,
    id: GroupId,
) -> VResult<()> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let row = id.to_string();
    let parent = match records::get::<Group>(&tx, cipher, Table::Groups, &row) {
        Ok(group) => group.and_then(|g| g.parent),
        Err(VaultError::Corrupt(_)) => None,
        Err(error) => return Err(error),
    };
    if !records::delete(&tx, Table::Groups, &row)? {
        return Err(VaultError::not_found("group", id));
    }
    for (host_row, mut host) in records::list::<Host>(&tx, cipher, Table::Hosts)? {
        if host.group == Some(id) {
            host.group = None;
            records::put(&tx, cipher, Table::Hosts, &host_row, &host)?;
        }
    }
    for (group_row, mut child) in records::list::<Group>(&tx, cipher, Table::Groups)? {
        if child.parent == Some(id) {
            child.parent = parent;
            records::put(&tx, cipher, Table::Groups, &group_row, &child)?;
        }
    }
    tx.commit()?;
    Ok(())
}
