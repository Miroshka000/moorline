use super::*;
use moorline_testkit::fixtures::{Fixtures, fixture_time, ids, new_host};

fn now() -> DateTime<Utc> {
    fixture_time() + chrono::Duration::hours(1)
}

#[test]
fn every_demo_host_survives_a_round_trip() {
    let hosts = Fixtures::demo().hosts;
    for host in &hosts {
        let form = HostForm::from_host(host);
        let mut back = form.apply(host.clone(), &hosts, now()).unwrap();
        assert_eq!(back.updated_at, now(), "{}", host.label);
        back.updated_at = host.updated_at;
        assert_eq!(&back, host, "{}", host.label);
    }
}

#[test]
fn a_new_host_needs_an_address_and_a_user() {
    let host = new_host("", "");
    let form = HostForm {
        port: "abc".into(),
        ..HostForm::default()
    };
    assert_eq!(
        form.apply(host, &[], now()).unwrap_err(),
        [
            HostProblem::AddressMissing,
            HostProblem::Port,
            HostProblem::UserMissing
        ]
    );
}

#[test]
fn defaults_fill_the_gaps() {
    let form = HostForm {
        address: " db.internal ".into(),
        username: "admin".into(),
        tags: "prod, db prod,,".into(),
        env: "APP_ENV=prod\n\nLANG=C.UTF-8".into(),
        color: "#AABBCC".into(),
        keepalive: "0".into(),
        ..HostForm::default()
    };
    let host = form.apply(new_host("", ""), &[], now()).unwrap();
    assert_eq!(host.label, "db.internal");
    assert_eq!(host.port, DEFAULT_SSH_PORT);
    assert_eq!(host.tags, ["prod", "db"]);
    assert_eq!(host.env.get("LANG").map(String::as_str), Some("C.UTF-8"));
    assert_eq!(host.appearance.color.as_deref(), Some("#aabbcc"));
    assert_eq!(host.keepalive_secs, None);
    assert_eq!(host.startup_command, None);
}

#[test]
fn bad_env_lines_colors_and_keepalives_are_named() {
    let form = HostForm {
        address: "h".into(),
        username: "u".into(),
        env: "OK=1\nBAD NAME=2".into(),
        color: "red".into(),
        keepalive: "-5".into(),
        ..HostForm::default()
    };
    assert_eq!(
        form.apply(new_host("", ""), &[], now()).unwrap_err(),
        [
            HostProblem::Keepalive,
            HostProblem::EnvLine(2),
            HostProblem::Color
        ]
    );
}

#[test]
fn a_jump_chain_back_to_the_host_is_refused() {
    let hosts = Fixtures::demo().hosts;
    // db-1 jumps through the bastion; making the bastion jump through db-1 closes a loop.
    let bastion = hosts.iter().find(|h| h.id == ids::BASTION).unwrap();
    let mut form = HostForm::from_host(bastion);
    form.jump_hosts = vec![ids::DB_1];
    assert_eq!(
        form.apply(bastion.clone(), &hosts, now()).unwrap_err(),
        [HostProblem::Jump(JumpProblem::Cycle(ids::BASTION))]
    );
}

#[test]
fn proxy_problems_come_through() {
    let form = HostForm {
        address: "h".into(),
        username: "u".into(),
        proxy: ProxyForm {
            kind: super::super::proxy::ProxyType::Socks5,
            port: "1080".into(),
            ..ProxyForm::default()
        },
        ..HostForm::default()
    };
    assert_eq!(
        form.apply(new_host("", ""), &[], now()).unwrap_err(),
        [HostProblem::Proxy(ProxyProblem::AddressMissing)]
    );
}
