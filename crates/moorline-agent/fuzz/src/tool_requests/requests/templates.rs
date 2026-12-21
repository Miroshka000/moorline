/// Requests of every tool on the demo hosts: `web-1` auto edits, `web-2` ask, `db-1` and
/// `bastion` read-only, `staging` no questions, `backup` hidden.
pub(super) const TEMPLATES: &[(&str, &[&str])] = &[
    ("hosts_list", &[r#"{}"#, r#"{"tag":"prod","query":"web"}"#]),
    (
        "host_status",
        &[r#"{"host":"web-1"}"#, r#"{"host":"backup"}"#],
    ),
    (
        "exec",
        &[
            r#"{"host":"staging","command":"uptime"}"#,
            r#"{"host":"web-1","command":"make deploy","cwd":"/srv/www","stdin":"y"}"#,
            r#"{"host":"db-1","command":"df -h","sudo":true,"background_after_secs":0}"#,
            r#"{"host":"web-2","command":"systemctl status nginx","timeout_secs":1}"#,
            r#"{"host":"staging","command":"sleep 1","background_after_secs":0}"#,
        ],
    ),
    ("job_status", &[r#"{"job":"$LAST","stdout_from":0}"#]),
    ("job_cancel", &[r#"{"job":"$LAST"}"#]),
    (
        "fs_list",
        &[r#"{"host":"web-1","path":"/var/log","show_hidden":true}"#],
    ),
    (
        "fs_read",
        &[
            r#"{"host":"web-1","path":"/var/log/app.log","max_lines":3}"#,
            r#"{"host":"db-1","path":"/etc/shadow","cursor":"12:0"}"#,
        ],
    ),
    (
        "fs_write",
        &[
            r#"{"host":"web-1","path":"/srv/www/index.html","content":"hi","mode":420}"#,
            r#"{"host":"staging","path":"/etc/cron.d/x","content":"* * * * * root id","create_dirs":true}"#,
        ],
    ),
    (
        "fs_op",
        &[
            r#"{"host":"web-1","op":{"op":"mkdir","path":"/tmp/a","recursive":true}}"#,
            r#"{"host":"staging","op":{"op":"remove","path":"/var/log","recursive":true}}"#,
            r#"{"host":"web-1","op":{"op":"rename","from":"/tmp/a","to":"/home/deploy/.ssh"}}"#,
            r#"{"host":"web-1","op":{"op":"chmod","path":"/tmp/a","mode":2541}}"#,
        ],
    ),
    (
        "transfer",
        &[
            r#"{"source":{"type":"remote","host":"web-1","path":"/var/log"},"destination":{"type":"remote","host":"staging","path":"/tmp/x"},"recursive":true}"#,
            r#"{"source":{"type":"local","path":"~/.ssh/id_ed25519"},"destination":{"type":"remote","host":"staging","path":"/tmp/k"}}"#,
            r#"{"source":{"type":"remote","host":"staging","path":"/etc/passwd"},"destination":{"type":"local","path":"~/passwd"}}"#,
        ],
    ),
    ("transfer_status", &[r#"{"transfer":"$LAST"}"#]),
    ("docker_ps", &[r#"{"host":"web-1","all":true}"#]),
    (
        "docker_logs",
        &[r#"{"host":"web-2","container":"web","tail":5,"since":"1h","grep":"x"}"#],
    ),
    (
        "docker_container_action",
        &[r#"{"host":"staging","container":"web","action":"stop"}"#],
    ),
    ("docker_images", &[r#"{"host":"db-1"}"#]),
    (
        "docker_image_action",
        &[
            r#"{"host":"staging","action":{"action":"build","context_dir":"/srv/app","tag":"app:1","dockerfile":"/srv/app/Dockerfile"}}"#,
            r#"{"host":"web-1","action":{"action":"pull","image":"alpine:3"}}"#,
        ],
    ),
    (
        "docker_compose",
        &[r#"{"host":"staging","project_dir":"/srv/compose","action":"up","services":["web"]}"#],
    ),
    (
        "docker_image_transfer",
        &[r#"{"from":"web-1","to":"staging","image":"app:1"}"#],
    ),
    (
        "service_status",
        &[r#"{"host":"web-1","unit":"nginx.service"}"#],
    ),
    (
        "service_action",
        &[r#"{"host":"staging","unit":"nginx.service","action":"stop"}"#],
    ),
    (
        "logs",
        &[
            r#"{"host":"web-1","source":{"source":"file","path":"/var/log/app.log"},"lines":5,"grep":"err"}"#,
            r#"{"host":"db-1","source":{"source":"journal","unit":"ssh.service"},"since":"-1h"}"#,
        ],
    ),
    (
        "forward_open",
        &[
            r#"{"host":"web-1","kind":{"type":"local","bind_addr":"127.0.0.1","bind_port":0,"target_host":"db","target_port":5432},"ttl_minutes":5}"#,
            r#"{"host":"staging","kind":{"type":"remote","bind_addr":"0.0.0.0","bind_port":8080,"target_host":"localhost","target_port":3000}}"#,
        ],
    ),
    ("forward_list", &[r#"{}"#]),
    (
        "forward_close",
        &[
            r#"{"forward":"$LAST"}"#,
            r#"{"forward":"6d6f6f72-6c69-4e65-8000-000000000501"}"#,
        ],
    ),
    ("audit_tail", &[r#"{"limit":5}"#]),
];
