//! The vault passes the conformance suites of its traits (moorline-testkit).

mod support;

use async_trait::async_trait;
use moorline_testkit::conformance::{self, AuditTamper, VaultFixture};
use support::{MASTER, TestVault};

fn fixture(tv: &TestVault) -> VaultFixture<'_> {
    VaultFixture {
        vault: &*tv.parts.vault,
        master: MASTER,
    }
}

#[tokio::test]
async fn vault_conforms() {
    let tv = TestVault::unlocked().await;
    conformance::vault(&fixture(&tv), &tv.events).await;
}

#[tokio::test]
async fn host_store_conforms() {
    let tv = TestVault::unlocked().await;
    conformance::host_store(&*tv.parts.hosts, &fixture(&tv), &tv.events).await;
}

#[tokio::test]
async fn identity_store_conforms() {
    let tv = TestVault::unlocked().await;
    conformance::identity_store(&*tv.parts.identities, &*tv.parts.secrets, &fixture(&tv)).await;
}

#[tokio::test]
async fn known_hosts_conform() {
    let tv = TestVault::unlocked().await;
    conformance::known_hosts(&*tv.parts.known_hosts, &fixture(&tv)).await;
}

#[tokio::test]
async fn audit_log_conforms() {
    let tv = TestVault::unlocked().await;
    let tamper = FileTamper(&tv);
    conformance::audit_log(&*tv.parts.audit, &fixture(&tv), &tv.events, Some(&tamper)).await;
}

/// Changes the audit table in the SQLite file directly, without the vault key.
struct FileTamper<'a>(&'a TestVault);

#[async_trait]
impl AuditTamper for FileTamper<'_> {
    async fn alter(&self, seq: u64) {
        let conn = self.0.raw();
        let seq = i64::try_from(seq).unwrap();
        let mut data: Vec<u8> = conn
            .query_row("SELECT data FROM audit WHERE seq = ?1", [seq], |r| r.get(0))
            .unwrap();
        let last = data.len() - 1;
        data[last] ^= 0x01;
        conn.execute(
            "UPDATE audit SET data = ?1 WHERE seq = ?2",
            rusqlite::params![data, seq],
        )
        .unwrap();
    }

    async fn drop_tail(&self, count: u64) {
        let conn = self.0.raw();
        conn.execute(
            "DELETE FROM audit WHERE seq > (SELECT MAX(seq) FROM audit) - ?1",
            [i64::try_from(count).unwrap()],
        )
        .unwrap();
    }
}
