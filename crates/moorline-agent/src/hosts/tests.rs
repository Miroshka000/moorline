use super::status_parse::parse_status;
use moorline_api::agent::AgentMode;
use moorline_api::agent::HostSummary;
use moorline_api::ids::HostId;

fn summary() -> HostSummary {
    HostSummary {
        id: HostId::new(),
        label: "web".into(),
        address: "10.0.0.1".into(),
        username: "deploy".into(),
        tags: vec![],
        mode: AgentMode::ReadOnly,
        connected: true,
    }
}

const LINUX: &str = "@os\nPRETTY_NAME=\"Debian GNU/Linux 13 (trixie)\"\nID=debian\n\
@kernel\nLinux 6.12.48-1-amd64\n@uptime\n3600.25 7000.00\n@load\n0.42 0.37 0.30 1/123 456\n\
@cpus\n4\n@mem\nMemTotal:        8126464 kB\nMemFree:          100000 kB\n\
MemAvailable:    6078464 kB\n@df\nFilesystem     1024-blocks      Used Available Capacity Mounted on\n\
overlay           41943040  17825792  24117248      43% /\ntmpfs                65536         0     65536       0% /dev\n\
/dev/sda1         41943040  17825792  24117248      43% /etc/hosts\n\
/dev/sdb1        104857600  62914560  41943040      61% /var/lib/my data\n\
@docker\n/usr/bin/docker\n@systemd\n@end\n";

#[test]
fn a_linux_report_fills_every_field() {
    let status = parse_status(summary(), LINUX);
    assert_eq!(status.os.as_deref(), Some("Debian GNU/Linux 13 (trixie)"));
    assert_eq!(status.kernel.as_deref(), Some("Linux 6.12.48-1-amd64"));
    assert_eq!(status.uptime_secs, Some(3600));
    assert_eq!(status.load, Some([0.42, 0.37, 0.30]));
    assert_eq!(status.cpu_count, Some(4));
    assert_eq!(
        (status.mem_total_mb, status.mem_used_mb),
        (Some(7936), Some(2000))
    );
    let mounts: Vec<&str> = status.disks.iter().map(|d| d.mount.as_str()).collect();
    assert_eq!(mounts, ["/", "/var/lib/my data"]);
    assert_eq!(status.disks[1].total_mb, 102_400);
    assert!(status.docker_available);
    assert!(!status.systemd_available);
}

#[test]
fn macos_answers_and_missing_probes() {
    let mac = "@os\nProductName:\tmacOS\nProductVersion:\t15.2\n@load\n{ 1.23 1.10 1.00 }\n@end\n";
    let status = parse_status(summary(), mac);
    assert_eq!(status.os.as_deref(), Some("macOS 15.2"));
    assert_eq!(status.load, Some([1.23, 1.10, 1.00]));
    assert_eq!(status.uptime_secs, None);
    assert!(status.disks.is_empty());
    let nothing = parse_status(summary(), "sh: 1: /bin/sh: not found\n");
    assert_eq!(nothing.os, None);
}
