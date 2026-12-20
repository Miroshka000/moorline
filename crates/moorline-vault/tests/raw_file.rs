//! Without the master password nothing is readable: the files on disk hold no password, key,
//! address, login, note, snippet, env value or command, while the vault is open and after it is
//! closed; the data comes back only with the master password.

mod support;

use chrono::Utc;
use moorline_api::KError;
use moorline_api::agent::{AgentSettings, PermissionRule, RuleAction, RuleScope};
use moorline_api::forward::{ForwardKind, ForwardSpec};
use moorline_api::ids::{ForwardId, GroupId, HostId, SnippetId};
use moorline_api::model::{
    AuditOutcome, Group, Host, IdentityKind, KnownHost, NewAuditEntry, ProxySpec, Snippet,
};
use moorline_api::secret::SecretBytes;
use moorline_testkit::env::{TestEnv, TestKey};
use moorline_testkit::fixtures::new_host;
use support::{MASTER, TestVault, secret};

/// Every value the test stores, each findable as plain text if it ever reached the disk.
const MARKERS: &[&str] = &[
    "p4raw-host-label",
    "p4raw-address.example.org",
    "p4raw-login",
    "p4raw-note",
    "P4RAW_ENV_NAME",
    "p4raw-env-value",
    "p4raw-startup-command",
    "p4raw-proxy-command",
    "p4raw-tag",
    "p4raw-group",
    "p4raw-password",
    "p4raw-key-passphrase",
    "p4raw-identity-label",
    "p4raw-snippet-name",
    "p4raw-snippet-body",
    "p4raw-known-endpoint.example.org",
    "p4raw-forward-target.example.org",
    "p4raw-rule-command",
    "p4raw-sensitive-path",
    "p4raw-audit-client",
    "p4raw-audit-command",
];
/// Shorter base64 lines of a key file could turn up in random ciphertext by chance.
const MIN_KEY_LINE: usize = 16;

fn marked_host(group: GroupId) -> Host {
    let mut host = new_host("p4raw-host-label", "p4raw-address.example.org");
    host.username = "p4raw-login".into();
    host.notes = "p4raw-note".into();
    host.env
        .insert("P4RAW_ENV_NAME".into(), "p4raw-env-value".into());
    host.startup_command = Some("p4raw-startup-command".into());
    host.proxy = Some(ProxySpec::Command {
        command: "p4raw-proxy-command %h %p".into(),
    });
    host.tags = vec!["p4raw-tag".into()];
    host.group = Some(group);
    host
}

async fn fill_hosts(tv: &TestVault) -> Host {
    let hosts = &tv.parts.hosts;
    let group = Group {
        id: GroupId::new(),
        name: "p4raw-group".into(),
        parent: None,
        sort_index: 0,
    };
    hosts.upsert_group(group.clone()).await.unwrap();
    let host = marked_host(group.id);
    hosts.upsert_host(host.clone()).await.unwrap();
    let snippet = Snippet {
        id: SnippetId::new(),
        name: "p4raw-snippet-name".into(),
        body: "p4raw-snippet-body {{x}}".into(),
        description: String::new(),
        tags: Vec::new(),
    };
    hosts.upsert_snippet(snippet).await.unwrap();
    let forward = ForwardSpec {
        host: host.id,
        kind: ForwardKind::Local {
            bind_addr: "127.0.0.1".into(),
            bind_port: 15432,
            target_host: "p4raw-forward-target.example.org".into(),
            target_port: 5432,
        },
        auto_start: true,
        label: None,
        created_by: None,
        expires_at: None,
    };
    hosts
        .upsert_forward(ForwardId::new(), forward)
        .await
        .unwrap();
    host
}

/// Returns the text of the generated private key.
async fn fill_identities(tv: &TestVault) -> String {
    let identities = &tv.parts.identities;
    let password = Some(secret("p4raw-password"));
    identities
        .add_identity(
            "p4raw-identity-label".into(),
            IdentityKind::Password,
            None,
            password,
        )
        .await
        .unwrap();
    let key_file = IdentityKind::KeyFile {
        path: "/home/u/.ssh/id".into(),
        has_passphrase: true,
    };
    let passphrase = Some(secret("p4raw-key-passphrase"));
    identities
        .add_identity("file".into(), key_file, None, passphrase)
        .await
        .unwrap();
    let (key_id, _) = identities.generate_key("generated".into()).await.unwrap();
    let private_key = tv.parts.secrets.private_key(key_id).await.unwrap();
    String::from_utf8(private_key.expose().to_vec()).unwrap()
}

async fn fill_the_rest(tv: &TestVault, host: HostId) {
    let known = KnownHost {
        host: Some(host),
        endpoint: "p4raw-known-endpoint.example.org:22".into(),
        key_type: "ssh-ed25519".into(),
        fingerprint: "SHA256:abc".into(),
        public_key: "ssh-ed25519 AAAA".into(),
        first_seen: Utc::now(),
    };
    tv.parts.known_hosts.save(known).await.unwrap();
    let rule = PermissionRule::parse(
        "exec(p4raw-rule-command *)",
        RuleAction::Deny,
        RuleScope::All,
    );
    let settings = AgentSettings {
        rules: vec![rule.unwrap()],
        sensitive_paths: vec!["p4raw-sensitive-path/**".into()],
        ..AgentSettings::default()
    };
    tv.parts.hosts.set_agent_settings(settings).await.unwrap();
    let entry = NewAuditEntry {
        at: Utc::now(),
        client: "p4raw-audit-client".into(),
        tool: "exec".into(),
        hosts: vec![host],
        args_summary: "p4raw-audit-command --flag".into(),
        outcome: AuditOutcome::Ok,
    };
    tv.parts.audit.append(entry).await.unwrap();
}

/// The longer base64 lines of a private key file: the key material itself.
fn key_lines(text: &str) -> Vec<String> {
    text.lines()
        .filter(|line| !line.starts_with("-----") && line.len() >= MIN_KEY_LINE)
        .map(str::to_owned)
        .collect()
}

fn utf16(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

/// Every byte of every file in the vault folder (database, WAL, shared memory).
fn all_files(tv: &TestVault) -> Vec<(String, Vec<u8>)> {
    std::fs::read_dir(tv.dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_file())
        .map(|path| (path.display().to_string(), std::fs::read(&path).unwrap()))
        .collect()
}

fn assert_nothing_readable(tv: &TestVault, key_lines: &[String], when: &str) {
    let files = all_files(tv);
    assert!(!files.is_empty());
    for (name, bytes) in &files {
        for marker in MARKERS {
            assert!(
                !contains(bytes, marker.as_bytes()),
                "{when}: `{marker}` in {name}"
            );
            assert!(
                !contains(bytes, &utf16(marker)),
                "{when}: UTF-16 `{marker}` in {name}"
            );
        }
        for line in key_lines {
            assert!(
                !contains(bytes, line.as_bytes()),
                "{when}: private key text in {name}"
            );
        }
    }
}

/// Drops `tv`'s connection to the file and opens a new one, as the next start of the app does.
async fn closed_and_reopened(tv: TestVault) -> TestVault {
    let TestVault {
        dir,
        events,
        keys,
        parts,
    } = tv;
    drop(parts);
    let parts = support::open(dir.path(), &events, &keys).await;
    TestVault {
        dir,
        events,
        keys,
        parts,
    }
}

/// The locked vault gives nothing out, and only the master password opens it again.
async fn assert_only_the_master_opens(tv: &TestVault, host: &Host) {
    let hosts = &tv.parts.hosts;
    assert!(matches!(
        hosts.host(host.id).await,
        Err(KError::VaultLocked)
    ));
    let wrong = tv.parts.vault.unlock(secret("not the master"), false).await;
    assert!(matches!(wrong, Err(KError::AuthFailed(_))));
    assert!(matches!(hosts.hosts().await, Err(KError::VaultLocked)));

    tv.parts.vault.unlock(secret(MASTER), false).await.unwrap();
    assert_eq!(&hosts.host(host.id).await.unwrap(), host);
    assert_eq!(tv.parts.identities.identities().await.unwrap().len(), 3);
    let tail = tv.parts.audit.tail(1, None).await.unwrap();
    assert_eq!(tail[0].record.args_summary, "p4raw-audit-command --flag");
}

#[tokio::test]
async fn the_files_hold_no_readable_data() {
    let tv = TestVault::unlocked().await;
    let host = fill_hosts(&tv).await;
    let key_text = fill_identities(&tv).await;
    fill_the_rest(&tv, host.id).await;
    let lines = key_lines(&key_text);
    assert!(lines.len() >= 3, "{key_text}");
    assert_nothing_readable(&tv, &lines, "while open");

    tv.parts.vault.lock().await.unwrap();
    let tv = closed_and_reopened(tv).await;
    assert_nothing_readable(&tv, &lines, "after closing");
    // Row ids stay in the open by design: finding one shows the scan reads the real data.
    let everything: Vec<u8> = all_files(&tv).into_iter().flat_map(|(_, b)| b).collect();
    assert!(contains(&everything, host.id.to_string().as_bytes()));
    assert_only_the_master_opens(&tv, &host).await;
}

#[tokio::test]
async fn an_imported_key_never_reaches_the_disk_as_text() {
    let tv = TestVault::unlocked().await;
    let key = TestEnv::from_env().private_key(TestKey::Rsa).unwrap();
    let kind = IdentityKind::StoredKey {
        public_key: String::new(),
        has_passphrase: false,
    };
    let bytes = Some(SecretBytes::new(key.clone().into_bytes()));
    tv.parts
        .identities
        .add_identity("rsa".into(), kind, bytes, None)
        .await
        .unwrap();
    assert_nothing_readable(&tv, &key_lines(&key), "an imported RSA key");
}
