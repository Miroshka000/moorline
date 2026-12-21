//! A typical `~/.ssh/config` with jump hosts, an inline jump chain, a ProxyCommand, forwards,
//! `Include`, `Host *` defaults and a `Match` block becomes the right `Host`s.

mod support;

use moorline_api::KError;
use moorline_api::forward::ForwardKind;
use moorline_api::ids::HostId;
use moorline_api::model::{Host, ProxySpec};
use moorline_api::store::SshConfigImporter;
use moorline_config::{OpenSshConfigImporter, SshConfigImport};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use support::PROXY_ORDER;

const CONFIG: &str = "\
# A typical ~/.ssh/config
Include config.d/*

Host bastion
    HostName bastion.example.net
    User jump
    Port 2222
    IdentityFile ~/.ssh/id_bastion
    ForwardAgent yes
    ServerAliveInterval 30

Host app
    HostName app.internal
    User deploy
    ProxyJump bastion
    IdentityFile ~/.ssh/id_app
    LocalForward 8080 localhost:80
    LocalForward 127.0.0.1:5433 db.internal:5432
    DynamicForward 1080
    RemoteForward 9000 localhost:3000
    LocalForward 8443 /run/app.sock
    SetEnv APP_ENV=staging

Host db
    HostName 10.2.0.7
    ProxyJump ops@gw.corp.example:2200,10.1.0.5

Host legacy
    HostName legacy.example.org
    ProxyCommand ssh -W %h:%p bastion

Host web1 web2
    HostName %h.example.com

Match host *.corp exec \"test -f /tmp/vpn\"
    ProxyJump none

Host *.internal
    Port 2201

Host *
    User fallback
    IdentityFile ~/.ssh/id_default
    ServerAliveInterval 60
";

const INCLUDED: &str = "Host extra\n    HostName extra.example.org\n    Port 2200\n";

struct Imported {
    _home: tempfile::TempDir,
    home: PathBuf,
    import: SshConfigImport,
}

fn import(config: &str) -> Imported {
    import_with(config, &[("config.d/extra", INCLUDED)])
}

/// Imports `config` from `<home>/.ssh/config`, with `files` written next to it.
fn import_with(config: &str, files: &[(&str, &str)]) -> Imported {
    let files: Vec<(&str, &[u8])> = files.iter().map(|(n, t)| (*n, t.as_bytes())).collect();
    let (home, path) = support::home_with(config, &files);
    Imported {
        home: home.path().to_path_buf(),
        import: support::import(home.path(), &path, "me"),
        _home: home,
    }
}

impl Imported {
    fn host(&self, label: &str) -> &Host {
        support::host(&self.import, label)
    }

    fn labels(&self, ids: &[HostId]) -> Vec<&str> {
        let hosts = &self.import.preview.hosts;
        let label = |id: &HostId| hosts.iter().find(|h| h.id == *id).unwrap().label.as_str();
        ids.iter().map(label).collect()
    }

    fn key(&self, name: &str) -> String {
        self.home
            .join(".ssh")
            .join(name)
            .to_string_lossy()
            .into_owned()
    }

    fn keys_of(&self, label: &str) -> Vec<String> {
        let id = self.host(label).id;
        let files = &self.import.identity_files;
        files
            .iter()
            .find(|(h, _)| *h == id)
            .map(|(_, f)| f.clone())
            .unwrap_or_default()
    }

    fn forwards_of(&self, label: &str) -> Vec<&ForwardKind> {
        let id = self.host(label).id;
        let forwards = &self.import.forwards;
        forwards
            .iter()
            .filter(|(_, f)| f.host == id)
            .map(|(_, f)| &f.kind)
            .collect()
    }
}

#[test]
fn hosts_come_in_config_order_with_their_jump_hosts_first() {
    let imported = import(CONFIG);
    let labels: Vec<&str> = imported
        .import
        .preview
        .hosts
        .iter()
        .map(|h| h.label.as_str())
        .collect();
    assert_eq!(
        labels,
        [
            "extra",
            "bastion",
            "app",
            "ops@gw.corp.example:2200",
            "10.1.0.5",
            "db",
            "legacy",
            "web1",
            "web2"
        ]
    );
}

#[test]
fn a_jump_host_and_the_host_behind_it() {
    let imported = import(CONFIG);
    let bastion = imported.host("bastion");
    assert_eq!(
        (
            bastion.address.as_str(),
            bastion.port,
            bastion.username.as_str()
        ),
        ("bastion.example.net", 2222, "jump")
    );
    assert!(bastion.agent_forwarding);
    assert_eq!(bastion.keepalive_secs, Some(30), "the first value wins");
    assert!(bastion.jump_hosts.is_empty() && bastion.proxy.is_none());

    let app = imported.host("app");
    assert_eq!(
        (app.address.as_str(), app.port, app.username.as_str()),
        ("app.internal", 22, "deploy")
    );
    assert_eq!(app.jump_hosts, vec![bastion.id]);
    assert!(!app.agent_forwarding);
    assert_eq!(app.keepalive_secs, Some(60), "from Host *");
    let env = BTreeMap::from([("APP_ENV".to_owned(), "staging".to_owned())]);
    assert_eq!(app.env, env);
    assert_eq!(
        imported.keys_of("app"),
        [imported.key("id_app"), imported.key("id_default")]
    );
    assert_eq!(
        imported.keys_of("bastion"),
        [imported.key("id_bastion"), imported.key("id_default")]
    );
}

#[test]
fn inline_hops_become_hosts_of_their_own() {
    let imported = import(CONFIG);
    let db = imported.host("db");
    assert_eq!(
        (db.address.as_str(), db.username.as_str()),
        ("10.2.0.7", "fallback")
    );
    assert_eq!(
        imported.labels(&db.jump_hosts),
        ["ops@gw.corp.example:2200", "10.1.0.5"]
    );
    let gateway = imported.host("ops@gw.corp.example:2200");
    assert_eq!(
        (
            gateway.address.as_str(),
            gateway.port,
            gateway.username.as_str()
        ),
        ("gw.corp.example", 2200, "ops")
    );
    let hop = imported.host("10.1.0.5");
    assert_eq!(
        (hop.address.as_str(), hop.port, hop.username.as_str()),
        ("10.1.0.5", 22, "fallback")
    );
    assert!(imported.forwards_of("10.1.0.5").is_empty());
}

#[test]
fn proxy_command_patterns_and_includes() {
    let imported = import(CONFIG);
    let legacy = imported.host("legacy");
    let command = ProxySpec::Command {
        command: "ssh -W %h:%p bastion".into(),
    };
    assert_eq!(legacy.proxy, Some(command));
    assert!(legacy.jump_hosts.is_empty());
    assert_eq!(imported.host("web1").address, "web1.example.com");
    assert_eq!(imported.host("web2").address, "web2.example.com");
    let extra = imported.host("extra");
    assert_eq!(
        (extra.address.as_str(), extra.port),
        ("extra.example.org", 2200)
    );
    assert_eq!(
        imported.host("app").port,
        22,
        "`Host *.internal` matches names, not addresses"
    );
}

#[test]
fn forwards_are_saved_for_their_host() {
    let imported = import(CONFIG);
    let local = |bind: &str, port, target: &str, target_port| ForwardKind::Local {
        bind_addr: bind.into(),
        bind_port: port,
        target_host: target.into(),
        target_port,
    };
    let expected = [
        local("localhost", 8080, "localhost", 80),
        local("127.0.0.1", 5433, "db.internal", 5432),
        ForwardKind::Remote {
            bind_addr: "localhost".into(),
            bind_port: 9000,
            target_host: "localhost".into(),
            target_port: 3000,
        },
        ForwardKind::Dynamic {
            bind_addr: "localhost".into(),
            bind_port: 1080,
        },
    ];
    assert_eq!(
        imported.forwards_of("app"),
        expected.iter().collect::<Vec<_>>()
    );
    let app = imported.host("app").id;
    assert!(
        imported
            .import
            .forwards
            .iter()
            .all(|(_, f)| f.host == app && f.auto_start)
    );
    let warnings = &imported.import.preview.warnings;
    assert!(
        warnings.iter().any(|w| w.contains("/run/app.sock")),
        "{warnings:?}"
    );
}

#[test]
fn match_blocks_follow_host_and_user_conditions_only() {
    let imported = import(CONFIG);
    let match_line = CONFIG.lines().position(|l| l.starts_with("Match")).unwrap() + 1;
    let warning = &imported.import.preview.warnings[0];
    assert!(
        warning.starts_with(&format!("line {match_line}: `Match` is followed only")),
        "{warning}"
    );
    // `Match host *.corp exec …` never holds: `exec` is not run, so db keeps its jump chain.
    assert_eq!(imported.host("db").jump_hosts.len(), 2);

    // Conditions on the host and the user are followed, as in `ssh`.
    let config = "Host work\n    HostName w.corp\n    User deploy\nMatch host *.corp user deploy\n    \
                  Port 2022\nHost plain\n    HostName plain.example\nMatch all\n    User matched\n";
    let imported = import(config);
    let plain = imported.host("plain");
    assert_eq!((plain.username.as_str(), plain.port), ("matched", 22));
    let work = imported.host("work");
    assert_eq!((work.username.as_str(), work.port), ("deploy", 2022));
    assert_eq!(imported.import.preview.warnings.len(), 2);
}

#[test]
fn an_include_inside_a_host_block_applies_to_that_block_only() {
    let config =
        "Host work-*\n    Include work.conf\nHost work-db personal\n    HostName %h.example\n";
    let imported = import_with(config, &[("work.conf", "User alice\nPort 2200\n")]);
    let work = imported.host("work-db");
    assert_eq!((work.username.as_str(), work.port), ("alice", 2200));
    let personal = imported.host("personal");
    assert_eq!((personal.username.as_str(), personal.port), ("me", 22));
}

#[test]
fn key_files_and_the_preview() {
    let imported = import(CONFIG);
    let expected = [
        imported.key("id_default"),
        imported.key("id_bastion"),
        imported.key("id_app"),
    ];
    assert_eq!(imported.import.preview.key_files, expected);
    let preview = imported.import.clone().into_preview();
    assert_eq!(preview.hosts, imported.import.preview.hosts);
    assert_eq!(preview.warnings, imported.import.preview.warnings);
    let kinds: Vec<_> = imported
        .import
        .forwards
        .iter()
        .map(|(_, f)| (f.host, &f.kind))
        .collect();
    let in_preview: Vec<_> = preview.forwards.iter().map(|f| (f.host, &f.kind)).collect();
    assert_eq!(in_preview, kinds);
    assert!(!preview.forwards.is_empty());
    assert_eq!(preview.identity_files, imported.import.identity_files);
}

#[test]
fn loops_and_long_chains_are_reported() {
    let config = "Host a\n  ProxyJump b\nHost b\n  ProxyJump a\nHost c\n  ProxyJump c\n";
    let imported = import(config);
    let warnings = &imported.import.preview.warnings;
    for label in ["a", "b", "c"] {
        let looped = format!("host `{label}`: ProxyJump leads back to this host");
        assert!(warnings.contains(&looped), "{warnings:?}");
    }
    let mut chain = String::new();
    for n in 0..12 {
        chain.push_str(&format!("Host h{n}\n  ProxyJump h{}\n", n + 1));
    }
    let imported = import(&chain);
    let h0 = imported.host("h0");
    assert_eq!(
        imported.labels(&h0.jump_hosts),
        ["h1"],
        "each host keeps its own jumps"
    );
    let long: Vec<&String> = imported
        .import
        .preview
        .warnings
        .iter()
        .filter(|w| w.contains("longer than 8"))
        .collect();
    assert_eq!(
        long.len(),
        4,
        "h0..h3 have more than 8 hops before them: {long:?}"
    );
}

/// `ssh -G` gives the same answers in `ssh_g.rs`.
#[test]
fn the_proxy_directive_read_first_wins() {
    let imported = import(PROXY_ORDER);
    let bastion = imported.host("bastion").id;
    let command = Some(ProxySpec::Command {
        command: "nc %h %p".into(),
    });
    for (label, jumps, proxy) in [
        ("legacy", vec![], command.clone()),
        ("jump-first", vec![bastion], None),
        ("command-first", vec![], command.clone()),
        ("direct", vec![], None),
        ("bastion", vec![], None),
        ("none-first", vec![], command),
    ] {
        let host = imported.host(label);
        assert_eq!((&host.jump_hosts, &host.proxy), (&jumps, &proxy), "{label}");
    }
    assert!(imported.import.preview.warnings.is_empty());
}

#[test]
fn an_order_hidden_in_an_included_file_is_reported() {
    let included = "Host twice\n    ProxyCommand nc %h %p\n    ProxyJump gw\n";
    let imported = import_with("Include more.conf\nHost gw\n", &[("more.conf", included)]);
    let twice = imported.host("twice");
    assert_eq!(imported.labels(&twice.jump_hosts), ["gw"]);
    assert_eq!(twice.proxy, None);
    let warnings = &imported.import.preview.warnings;
    let expected = "host `twice`: cannot tell whether ProxyJump or ProxyCommand comes first";
    assert!(
        warnings.iter().any(|w| w.starts_with(expected)),
        "{warnings:?}"
    );
}

#[test]
fn a_missing_file_is_not_found_and_a_broken_one_invalid() {
    let importer = OpenSshConfigImporter::new().with_local_user("me");
    let missing = importer.preview(Path::new("definitely/not/here/config"));
    assert!(matches!(missing, Err(KError::NotFound(_))), "{missing:?}");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config");
    std::fs::write(&path, "Host x\n  Port not-a-port\n").unwrap();
    assert!(matches!(importer.preview(&path), Err(KError::Invalid(_))));
}
