use moorline_api::model::Host;

/// One entry of a fake server's file system.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixtureFile {
    /// Absolute path.
    pub path: String,
    pub kind: FixtureFileKind,
    /// Permission bits.
    pub mode: u32,
    pub owner: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FixtureFileKind {
    Dir,
    File(Vec<u8>),
    Symlink(String),
}

/// Lines in `/var/log/app.log` on every fake server.
pub const APP_LOG_LINES: usize = 300;

/// The file tree of the fake server behind `host`: a home with an `.env` and `.ssh`, nginx config,
/// logs, a web root, releases with a `current` symlink and `/tmp`.
pub fn demo_files(host: &Host) -> Vec<FixtureFile> {
    let home = format!("/home/{}", host.username);
    let user = host.username.as_str();
    let mut files = vec![
        dir("/", "root", 0o755),
        dir("/etc", "root", 0o755),
        file("/etc/hostname", "root", 0o644, &format!("{}\n", host.label)),
        file("/etc/os-release", "root", 0o644, OS_RELEASE),
        dir("/etc/nginx", "root", 0o755),
        file("/etc/nginx/nginx.conf", "root", 0o644, NGINX_CONF),
        file("/etc/shadow", "root", 0o640, "root:*:20000:0:99999:7:::\n"),
        dir("/home", "root", 0o755),
        dir(&home, user, 0o750),
        file(
            &format!("{home}/notes.txt"),
            user,
            0o644,
            "Deploy on Tuesdays.\n",
        ),
        dir(&format!("{home}/app"), user, 0o755),
        file(
            &format!("{home}/app/.env"),
            user,
            0o600,
            "DATABASE_URL=postgres://app:s3cr3t@db/app\n",
        ),
        dir(&format!("{home}/.ssh"), user, 0o700),
        file(
            &format!("{home}/.ssh/authorized_keys"),
            user,
            0o600,
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIExample deploy@moorline\n",
        ),
        dir("/srv", "root", 0o755),
        dir("/srv/www", user, 0o755),
        file(
            "/srv/www/index.html",
            user,
            0o644,
            "<!doctype html><title>shop</title><h1>Shop</h1>\n",
        ),
        dir("/srv/releases", user, 0o755),
        dir("/srv/releases/1", user, 0o755),
        file("/srv/releases/1/VERSION", user, 0o644, "1.4.1\n"),
        dir("/srv/releases/2", user, 0o755),
        file("/srv/releases/2/VERSION", user, 0o644, "1.4.2\n"),
        symlink("/srv/current", user, "/srv/releases/2"),
        dir("/var", "root", 0o755),
        dir("/var/log", "root", 0o755),
        file("/var/log/app.log", user, 0o644, &app_log()),
        dir("/tmp", "root", 0o1777),
    ];
    files.sort_by(|a, b| a.path.cmp(&b.path));
    files
}

fn app_log() -> String {
    (1..=APP_LOG_LINES)
        .map(|n| {
            let level = if n % 25 == 0 { "ERROR" } else { "INFO" };
            format!(
                "2026-12-20T09:{:02}:{:02}Z {level} request {n} handled\n",
                n / 60 % 60,
                n % 60
            )
        })
        .collect()
}

fn dir(path: &str, owner: &str, mode: u32) -> FixtureFile {
    entry(path, owner, mode, FixtureFileKind::Dir)
}

fn file(path: &str, owner: &str, mode: u32, content: &str) -> FixtureFile {
    entry(
        path,
        owner,
        mode,
        FixtureFileKind::File(content.as_bytes().to_vec()),
    )
}

fn symlink(path: &str, owner: &str, target: &str) -> FixtureFile {
    entry(
        path,
        owner,
        0o777,
        FixtureFileKind::Symlink(target.to_owned()),
    )
}

fn entry(path: &str, owner: &str, mode: u32, kind: FixtureFileKind) -> FixtureFile {
    FixtureFile {
        path: path.to_owned(),
        kind,
        mode,
        owner: owner.to_owned(),
    }
}

const OS_RELEASE: &str =
    "PRETTY_NAME=\"Debian GNU/Linux 13 (trixie)\"\nID=debian\nVERSION_ID=\"13\"\n";

const NGINX_CONF: &str = "worker_processes auto;\nevents { worker_connections 1024; }\n\
http {\n    server {\n        listen 80;\n        root /srv/www;\n    }\n}\n";
