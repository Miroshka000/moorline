use super::ids::{STAGING, WEB_1};
use moorline_api::agent::{Container, DiskUsage, DockerImage, ServiceStatus};
use moorline_api::model::Host;

/// What a fake server reports about itself: system facts, docker and systemd state, journal.
#[derive(Debug, Clone)]
pub struct RemoteFacts {
    pub os: String,
    pub kernel: String,
    pub uptime_secs: u64,
    pub load: [f32; 3],
    pub cpu_count: u32,
    pub mem_total_mb: u64,
    pub mem_used_mb: u64,
    pub disks: Vec<DiskUsage>,
    /// `None` = no docker on the host.
    pub docker: Option<DockerState>,
    pub units: Vec<ServiceStatus>,
    /// `(unit, line)`, oldest first.
    pub journal: Vec<(String, String)>,
}

#[derive(Debug, Clone, Default)]
pub struct DockerState {
    pub containers: Vec<Container>,
    pub images: Vec<DockerImage>,
}

/// Facts of the fake server behind `host`: docker on `web-1` and `staging`, nginx and the app
/// unit on every host.
pub fn remote_facts(host: &Host) -> RemoteFacts {
    let docker = (host.id == WEB_1 || host.id == STAGING).then(|| demo_docker(&host.label));
    let units = vec![
        unit("nginx.service", "active", "running", "enabled", Some(812)),
        unit("ssh.service", "active", "running", "enabled", Some(601)),
        unit("app.service", "inactive", "dead", "disabled", None),
    ];
    let journal = (1..=40)
        .map(|n| {
            let unit = if n % 4 == 0 {
                "ssh.service"
            } else {
                "nginx.service"
            };
            let line = format!("Dec 20 09:{:02}:00 {} {unit}: event {n}", n, host.label);
            (unit.to_owned(), line)
        })
        .collect();
    RemoteFacts {
        os: "Debian GNU/Linux 13 (trixie)".to_owned(),
        kernel: "6.12.48-1-amd64".to_owned(),
        uptime_secs: 86_400 * 12 + 3_600 * 5,
        load: [0.42, 0.37, 0.30],
        cpu_count: 4,
        mem_total_mb: 7_936,
        mem_used_mb: 2_311,
        disks: vec![
            disk("/", 40_960, 17_408),
            disk("/var/lib/docker", 102_400, 61_440),
        ],
        docker,
        units,
        journal,
    }
}

fn unit(name: &str, active: &str, sub: &str, enabled: &str, pid: Option<u32>) -> ServiceStatus {
    ServiceStatus {
        unit: name.to_owned(),
        active: active.to_owned(),
        sub: sub.to_owned(),
        enabled: enabled.to_owned(),
        since: pid.map(|_| "Sun 2026-12-20 08:00:00 UTC".to_owned()),
        main_pid: pid,
        recent_log: String::new(),
    }
}

fn disk(mount: &str, total_mb: u64, used_mb: u64) -> DiskUsage {
    DiskUsage {
        mount: mount.to_owned(),
        total_mb,
        used_mb,
    }
}

fn demo_docker(host_label: &str) -> DockerState {
    let container = |id: &str, name: &str, image: &str, state: &str, ports: &str| Container {
        id: id.to_owned(),
        name: name.to_owned(),
        image: image.to_owned(),
        state: state.to_owned(),
        status: if state == "running" {
            "Up 3 hours"
        } else {
            "Exited (0) 2 days ago"
        }
        .to_owned(),
        ports: ports.to_owned(),
        compose_project: name.starts_with("shop-").then(|| "shop".to_owned()),
    };
    let image = |id: &str, repository: &str, tag: &str, size: &str| DockerImage {
        id: id.to_owned(),
        repository: repository.to_owned(),
        tag: tag.to_owned(),
        size: size.to_owned(),
        created: "2026-12-18 14:02:11 +0000 UTC".to_owned(),
    };
    DockerState {
        containers: vec![
            container(
                "3f2a9c01b7d4",
                "shop-web-1",
                "ghcr.io/acme/shop:1.4.2",
                "running",
                "0.0.0.0:8080->80/tcp",
            ),
            container(
                "7c1e0d9a2b33",
                "shop-db-1",
                "postgres:17",
                "running",
                "5432/tcp",
            ),
            container(
                "a91b4e7f0c12",
                &format!("{host_label}-migrate"),
                "ghcr.io/acme/shop:1.4.2",
                "exited",
                "",
            ),
        ],
        images: vec![
            image("sha256:4b1f9a2c", "ghcr.io/acme/shop", "1.4.2", "182MB"),
            image("sha256:9e0d7c33", "postgres", "17", "438MB"),
        ],
    }
}
