//! Reading the output of the `host_status` script.

use chrono::Utc;
use moorline_api::agent::{DiskUsage, HostStatus, HostSummary};
use std::collections::HashMap;

/// Disks reported at most.
const MAX_DISKS: usize = 16;
/// File systems that hold no data of their own.
const PSEUDO_FILESYSTEMS: &[&str] = &[
    "tmpfs", "devtmpfs", "udev", "shm", "none", "proc", "sysfs", "cgroup", "devfs", "map",
];
/// Mount points of runtime and kernel trees, and of single files a container gets bound in.
const PSEUDO_MOUNTS: &[&str] = &["/dev", "/run", "/sys", "/proc", "/etc"];

pub fn parse_status(host: HostSummary, output: &str) -> HostStatus {
    let sections = sections(output);
    let section = |name: &str| sections.get(name).map(String::as_str).unwrap_or_default();
    let (mem_total_mb, mem_used_mb) = memory(section("mem"));
    HostStatus {
        host,
        os: os_name(section("os")),
        kernel: first_line(section("kernel")),
        uptime_secs: uptime(section("uptime")),
        load: load(section("load")),
        cpu_count: first_line(section("cpus")).and_then(|n| n.parse().ok()),
        mem_total_mb,
        mem_used_mb,
        disks: disks(section("df")),
        docker_available: first_line(section("docker")).is_some(),
        systemd_available: first_line(section("systemd")).is_some(),
    }
}

/// `@name` lines start sections; text before the first one is ignored.
fn sections(output: &str) -> HashMap<String, String> {
    let mut sections: HashMap<String, String> = HashMap::new();
    let mut current: Option<String> = None;
    for line in output.lines() {
        if let Some(name) = line.strip_prefix('@') {
            current = Some(name.trim().to_owned());
            continue;
        }
        if let Some(name) = &current {
            let text = sections.entry(name.clone()).or_default();
            text.push_str(line);
            text.push('\n');
        }
    }
    sections
}

fn first_line(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(str::to_owned)
}

/// `PRETTY_NAME` of os-release, or `ProductName ProductVersion` of macOS `sw_vers`.
fn os_name(text: &str) -> Option<String> {
    let value = |key: &str| {
        text.lines().find_map(|line| {
            let rest = line.strip_prefix(key)?;
            let rest = rest.trim_start_matches([':', '=']).trim();
            Some(rest.trim_matches('"').to_owned()).filter(|v| !v.is_empty())
        })
    };
    value("PRETTY_NAME").or_else(|| {
        let name = value("ProductName")?;
        Some(match value("ProductVersion") {
            Some(version) => format!("{name} {version}"),
            None => name,
        })
    })
}

/// `/proc/uptime` (`12345.67 …`) or macOS `kern.boottime` (`{ sec = 1700000000, … }`).
fn uptime(text: &str) -> Option<u64> {
    let line = first_line(text)?;
    if let Some(rest) = line.split("sec = ").nth(1) {
        let boot: i64 = rest.split(',').next()?.trim().parse().ok()?;
        return u64::try_from(Utc::now().timestamp() - boot).ok();
    }
    let secs: f64 = line.split_whitespace().next()?.parse().ok()?;
    // Seconds since boot are far below 2^53: the float holds them exactly enough.
    (secs.is_finite() && secs >= 0.0).then_some(secs as u64)
}

/// `/proc/loadavg` (`0.42 0.37 0.30 1/123 456`) or macOS `vm.loadavg` (`{ 1.23 1.10 1.00 }`).
fn load(text: &str) -> Option<[f32; 3]> {
    let line = first_line(text)?;
    let mut numbers = line
        .split_whitespace()
        .filter(|w| !matches!(*w, "{" | "}"))
        .map(str::parse::<f32>);
    Some([
        numbers.next()?.ok()?,
        numbers.next()?.ok()?,
        numbers.next()?.ok()?,
    ])
}

/// Total and used MiB from `/proc/meminfo` (used = total − available).
fn memory(text: &str) -> (Option<u64>, Option<u64>) {
    let kib = |key: &str| -> Option<u64> {
        text.lines()
            .find_map(|line| line.strip_prefix(key)?.strip_prefix(':'))
            .and_then(|rest| rest.split_whitespace().next()?.parse().ok())
    };
    let Some(total) = kib("MemTotal") else {
        return (None, None);
    };
    let available = kib("MemAvailable").or_else(|| {
        Some(kib("MemFree")? + kib("Buffers").unwrap_or(0) + kib("Cached").unwrap_or(0))
    });
    let used = available.map(|free| total.saturating_sub(free) / 1024);
    (Some(total / 1024), used)
}

/// Rows of `df -kP` that hold data, in MiB.
fn disks(text: &str) -> Vec<DiskUsage> {
    let mut disks: Vec<DiskUsage> = Vec::new();
    for line in text.lines().skip(1) {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let [filesystem, blocks, used, _available, _capacity, mount @ ..] = fields.as_slice()
        else {
            continue;
        };
        let mount = mount.join(" ");
        let (Ok(blocks), Ok(used)) = (blocks.parse::<u64>(), used.parse::<u64>()) else {
            continue;
        };
        let pseudo = PSEUDO_FILESYSTEMS.contains(filesystem)
            || PSEUDO_MOUNTS
                .iter()
                .any(|p| mount == *p || mount.starts_with(&format!("{p}/")));
        if pseudo || blocks == 0 || disks.iter().any(|d| d.mount == mount) {
            continue;
        }
        disks.push(DiskUsage {
            mount,
            total_mb: blocks / 1024,
            used_mb: used / 1024,
        });
        if disks.len() == MAX_DISKS {
            break;
        }
    }
    disks
}

#[cfg(test)]
mod tests {
    use super::*;
    use moorline_api::agent::AgentMode;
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
        let mac =
            "@os\nProductName:\tmacOS\nProductVersion:\t15.2\n@load\n{ 1.23 1.10 1.00 }\n@end\n";
        let status = parse_status(summary(), mac);
        assert_eq!(status.os.as_deref(), Some("macOS 15.2"));
        assert_eq!(status.load, Some([1.23, 1.10, 1.00]));
        assert_eq!(status.uptime_secs, None);
        assert!(status.disks.is_empty());
        let nothing = parse_status(summary(), "sh: 1: /bin/sh: not found\n");
        assert_eq!(nothing.os, None);
    }
}
